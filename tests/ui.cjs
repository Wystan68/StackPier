const fs=require('fs'), assert=require('assert'),pp=require('puppeteer');
(async()=>{
fs.mkdirSync(".tools",{recursive:true});
const browser=await pp.launch({executablePath:process.env.PUPPETEER_EXECUTABLE_PATH,headless:true});
try{
let html=fs.readFileSync('ui/index.html','utf8');
for(const [tag,file] of Object.entries({'/*STYLE*/':'style.css','/*XCSS*/':'vendor/xterm.css','<!--ICONS-->':'icons.svg','/*XTERM*/':'vendor/xterm.js','/*FIT*/':'vendor/addon-fit.js','/*MARKDOWN*/':'vendor/markdown-it.min.js','/*PANELS*/':'panels.js','/*APP*/':'app.js'}))html=html.replace(tag,()=>fs.readFileSync('ui/'+file,'utf8'));
html=html.replace('/*LOGO*/',fs.readFileSync('ui/logo.png').toString('base64'))
  .replace('/*I18N*/',()=>fs.readFileSync('ui/i18n.js','utf8'))
  .replace('/*EN*/',()=>fs.readFileSync('ui/en.json','utf8'))
  .replaceAll('{{ENVAULT}}',process.env.TEST_WINDOWS?'Windows Credential Manager':'macOS Keychain')
  .replaceAll('{{VAULT}}',process.env.TEST_WINDOWS?'Windows 凭据管理器':'macOS 钥匙串');
const rules=fs.readFileSync('src/system_prompt.md','utf8').trim();
const protocol=fs.readFileSync('src/tool_protocol.md','utf8');
const page=await browser.newPage();
const errors=[];
page.on('pageerror',e=>{console.error(e);errors.push(e.message)});
page.on('console',m=>console.log(m.text()));
await page.setViewport({width:1180,height:766});
await page.evaluate(()=>{window.msg=[];window.ipc={postMessage:s=>msg.push(JSON.parse(s))}});
await page.setContent(html);
async function snap(name){await page.screenshot({path:'.tools/'+name+'.png'})}

await page.evaluate((rules,protocol)=>{
  const config={model:'local-chat',endpoint:'http://127.0.0.1:11434/v1/chat/completions'};
  const profiles=['应用服务器','数据库主机','备份服务','测试环境','文件存储'].map((name,i)=>({host:'server-'+(i+1)+'.local',user:'deploy',port:22,name,protocol:'ssh',key:''}));
  profiles[2].login_pin='SHA256:fixture';
  receive({type:'profiles',items:profiles});receive({type:'settings',config,prompt:rules,defaultPrompt:rules,protocol});
  window.fixture=(id)=>{
    receive({type:'opening',profile:profiles[id-1],id});receive({type:'connected',id});
    const output='Welcome to Ubuntu 24.04.2 LTS (GNU/Linux 6.8.0 x86_64)\r\n\r\n'+
      '  System information as of Wed Dec 30 08:42:06 CST 2026\r\n\r\n'+
      '  System load:   0.24             Processes:              186\r\n  Usage of /:    42.7%            Users logged in:          1\r\n  Memory usage:  38%              IPv4 address:      10.0.0.'+id+'\r\n\r\n'+
      'Last login: Wed Dec 30 08:30:12 2026 from 10.0.0.18\r\n'+
      '\x1b[32mdeploy@server-'+id+'\x1b[0m:\x1b[34m~\x1b[0m$ ls\r\n\x1b[34mapp   backups   config   data   logs   scripts   shared\x1b[0m\r\n'+
      '\x1b[32mdeploy@server-'+id+'\x1b[0m:\x1b[34m~\x1b[0m$ ';
    receive({type:'output',id,bytes:btoa(output)});
    for(let i=0;i<40;i++)receive({type:'stats',id,data:{system:'Linux test 6.8',cores:Object.fromEntries(Array.from({length:12},(_,j)=>[j,Math.min(100,15+5*j+10*Math.sin(i/4+j)+5*Math.cos(j+2*i))])),interfaces:[{name:'eth0',rx:240000,tx:83000,received:2500000000,sent:1500000000},{name:'docker0',rx:34000,tx:15000,received:200000000,sent:85000000}],load:'0.24 0.8 0.6',uptime:500000,cpu:30+Math.sin(i*.8)*15+Math.cos(i*3)*12,mem:3160000+300000*Math.cos(i),memTotal:8388608,disk:1298300,diskTotal:3045000,rx:260000+139000*Math.sin(i/2),tx:90000+80000*Math.cos(i/2)}});
    receive({type:'listing',id,path:'/home/deploy'+id,entries:['.cache','.config','.local','.ssh','app','backups','config','data','logs','scripts','shared','tmp','.bashrc','.profile','compose.yaml','deploy.sh','README.md','requirements.txt','项目文档.txt'].map((name,i)=>({name,dir:i<12,size:456*i,modified:1234567890}))});
    receive({type:'chat',ids:[id],notes:[{id,name:'test',text:'test'}],turns:[]});
  }
},rules,protocol);
await snap('start-v2');
await page.click('.profile:nth-child(3) button:first-child');
assert.equal(await page.evaluate(()=>msg.at(-1).action),'reconnect');
assert(await page.evaluate(()=>!('password' in msg.at(-1))));
await page.evaluate(()=>receive({type:'error',action:'reconnect',message:'请输入密码'}));
assert(await page.$eval('#fields',e=>!e.disabled));
await page.type('#secret','fixture');
await page.click('#connect');
assert(await page.evaluate(()=>msg.at(-1).action==='connect'&&msg.at(-1).remember));
assert.equal(await page.$eval('#secret',e=>e.value),'');
await page.evaluate(()=>receive({type:'error',action:'connect',message:'fixture'}));
await page.click('#auth');
assert(await page.$eval('#passwordOption',e=>e.hidden));
assert(await page.$eval('#savePassword',e=>!e.checked));
await page.click('#new');
await page.evaluate(()=>document.getElementById('toast').hidden=true);
async function setAppearance(language,fontSize,terminalSize){
  await page.click('#configure');
  await page.select('#language',language);
  await page.select('#fontSize',String(fontSize));
  await page.select('#terminalSize',String(terminalSize));
  await page.click('#savePrefs');
  const request=await page.evaluate(()=>msg.at(-1));
  assert.deepStrictEqual(request,{action:'savePreferences',preferences:{language,fontSize,terminalSize}});
  await page.evaluate(preferences=>{
    receive({type:'preferences',saved:true,preferences});
    $('toast').hidden=true;
  },request.preferences);
}
assert(await page.$eval('.brand img',img=>img.naturalWidth===128));
await setAppearance('en',15,17);
assert.equal(await page.$eval('#title',n=>n.textContent),'New connection');
assert.equal(await page.$eval('#host',n=>n.placeholder),'IP address or hostname');
assert.equal(await page.evaluate(()=>errorLabel('SSH 认证失败，请检查用户名、密码或私钥')),'SSH authentication failed. Check username, password or key');
await snap('english-v6');
await page.click('#configure');
await snap('settings-v6');
await page.click('#defaultSize');
await page.click('#settings [data-close]');
assert.equal(await page.evaluate(()=>prefs.fontSize),15);
await setAppearance('zh-CN',13,13);
await page.click('#configure');await page.click('#modelSettings');await snap('model-v2');
await page.click('#editPrompt');
assert.equal(await page.$eval('#prompt',e=>e.value),rules);
await snap('rules-v5');
await page.$eval('#prompt',e=>{e.value='维护前先备份';e.dispatchEvent(new Event('input'))});
await page.click('#savePrompt');
assert.deepStrictEqual(await page.evaluate(()=>msg.at(-1).request),{op:'savePrompt',prompt:'维护前先备份'});
await page.evaluate(()=>receive({type:'promptSaved',prompt:'维护前先备份'}));
await page.click('#editPrompt');
assert.equal(await page.$eval('#prompt',e=>e.value),'维护前先备份');
await page.click('#resetPrompt');
assert.equal(await page.$eval('#prompt',e=>e.value),rules);
await page.click('#rulesDialog [data-close]');
await page.click('#editPrompt');
assert.equal(await page.$eval('#prompt',e=>e.value),'维护前先备份');
await page.click('#rulesDialog [data-close]');
await page.click('#config [data-close]');
await page.click('#settings [data-close]');
await page.setViewport({width:1360,height:820});
await page.evaluate(()=>{fixture(2);fixture(1)});
await new Promise(r=>setTimeout(r,250));
await snap('desktop-v2');
await setAppearance('en',17,20);
assert(await page.evaluate(()=>[...sessions.values()].every(s=>s.term.options.fontSize===20)));
assert.equal(await page.$eval('#fileTitle',n=>n.textContent),'Files · SFTP');
assert.equal(await page.$eval('.profile.active span',n=>n.firstChild.textContent),'应用服务器');
await page.setViewport({width:1040,height:670});
await snap('english-small-v6');
await page.click('#details');
await page.click('[data-panel=cpu]');
assert((await page.$eval('#resourceFacts',n=>n.textContent)).includes('Logical cores'));
await page.click('[data-panel=network]');
await snap('network-v6');
await page.click('#overview [data-close]');
await page.setViewport({width:1360,height:820});
await setAppearance('zh-CN',13,13);
await page.click('.profile.active .managePassword');
await page.type('#newPassword','fixture');
await page.click('#applyPassword');
assert.deepStrictEqual(await page.evaluate(()=>msg.at(-1)),{action:'savePassword',id:1,password:'fixture'});
await page.click('.profile:nth-child(3) .managePassword');
await page.click('#forgetPassword');
assert.equal(await page.evaluate(()=>msg.at(-1).action),'forgetPassword');
await page.click('#notes');
await page.type('#noteText',' only server 1');
await page.click('#saveNote');
assert.equal(await page.evaluate(()=>msg.at(-1).request.id),1);
await page.evaluate(()=>receive({type:'noteSaved',id:1}));
await page.click('#toggleFiles');
assert(await page.$eval('#files',e=>e.clientWidth===0));
await page.click('#toggleFiles');
await page.click('#targets');
await page.click('#targetList input[value="2"]');
await page.click('#applyTargets');
assert.deepStrictEqual(await page.evaluate(()=>msg.at(-1).request.ids),[1,2]);
await page.evaluate(()=>receive({type:'chat',ids:[1,2],turns:[{question:'比较一下两台主机的当前负载。',answer:'应用服务器与数据库主机的负载均较低。两台主机的根分区都已使用 42.7%，暂时没有磁盘容量压力。'}]}));
await snap('joint-v2');
await page.setViewport({width:1040,height:670});
await snap('mini-v2');
await page.type('#question','test');
await page.click('#send');
assert.deepStrictEqual(await page.evaluate(()=>msg.at(-1).request),{op:'send',ids:[1,2],text:'test'});
await page.evaluate(()=>receive({type:'chat',ids:[1,2],turns:[],job:{run:10,question:'hi',review:{answer:'test',checks:[{host:'server1',reason:'demo',command:'uptime'}]}}}));
await page.click('.review .primary');
assert.equal(await page.evaluate(()=>msg.at(-1).request.run),10);
await page.click('.tab:first-child button:first-child');
assert.equal(await page.$eval('#path',e=>e.value),'/home/deploy2');
await page.keyboard.type('ls');
assert.equal(await page.evaluate(()=>msg.filter(m=>m.action==='input').at(-1).id),2);
await page.click('td:last-child button');
assert.equal(await page.evaluate(()=>msg.at(-1).id),2);
await page.evaluate(()=>receive({type:'closed',id:2}));
assert.equal(await page.$eval('#path',e=>e.value),'/home/deploy1');

await page.setViewport({width:1360,height:820});
await page.evaluate(()=>{
  const fence=String.fromCharCode(96).repeat(3);
  const answer=['## 运行状态分析','','**CPU 使用率正常**，请重点关注数据盘的增长。','','### 分区使用情况','','| 挂载点 | 使用率 | 建议 |','| --- | ---: | --- |','| / | 42.6% | 正常 |','| /data | **86%** | 检查日志 |','','### 建议操作','','1. 查看数据盘剩余容量。','2. 确认日志保留周期。','','> 以下检查只读取磁盘容量。','',fence+'bash','df -h /data',fence].join('\n');
  receive({type:'chat',ids:[1],turns:[{question:'分析当前服务器的磁盘容量。',answer}]});
});
await page.click('#expandChat');
await page.evaluate(()=>{document.querySelector('#messages').scrollTop=0;document.querySelector('#toast').hidden=true});
await snap('markdown-v3');
assert(await page.$eval('.codeFrame',e=>e.clientWidth>600));
assert(await page.$eval('.markdown',e=>e.scrollWidth<=e.clientWidth));
for(const selector of ['h2','h3','strong','ol','blockquote','table','pre code','.codeBar button'])assert(await page.$('.markdown '+selector),selector);
await page.evaluate(()=>receive({type:'chat',ids:[1],turns:[{question:'<button>test</button>',answer:'<img src=x onerror="bad()"> <script>bad()</script> ![external](https://example.test/a.png) [test](javascript:alert(0))'}]}));
assert.equal(await page.$$eval('#messages img,#messages script,#messages a,#messages button',a=>a.length),0);
await page.click('#expandChat');
await page.setViewport({width:1040,height:670});
await page.click('#details');await snap('details-v3');
await page.evaluate(()=>current.history.forEach((d,i)=>d.at=new Date(Date.now()-3000*(39-i)).toLocaleTimeString('zh-CN',{hour12:false})));
await page.click('#largeCharts .cpu');
assert.equal(await page.$$eval('.coreCard polyline',a=>a.length),12);
await snap('cpu-v4');
await page.click('[data-panel=memory]');
assert(await page.$eval('.memoryPlot polyline',e=>e.points.length===40));
await snap('memory-v4');
await page.hover('.memoryPlot');
assert(await page.$eval('.sampleCursor',e=>Math.abs(parseFloat(e.style.left)-50)<3));
await page.click('[data-panel=network]');
assert.equal(await page.$$eval('#recordTable tbody tr',rows=>rows.length),2);
assert((await page.$eval('#netTrends',n=>n.textContent)).includes('上行'));
await snap('network-v3');
const rows={
  mounts:[{path:'/data',device:'/dev/nvme1n1p1',kind:'xfs',total:209715200,used:180355072,free:29360128,percent:86},{path:'/',device:'/dev/nvme0n1p2',kind:'ext4',total:104857600,used:45088768,free:59768832,percent:43},{path:'/boot/efi',device:'/dev/nvme0n1p1',kind:'vfat',total:524288,used:52428,free:471860,percent:10},{path:'/run',device:'tmpfs',kind:'tmpfs',total:512000,used:12000,free:500000,percent:3}],
  docker:['api','worker','gateway','db','cache','scheduler','migrate'].map((name,i)=>({id:'0db16a370fe'+i,name,state:i===6?'exited':'running',status:i===6?'Exited (0) 3 days ago':'Up 4 days',image:['app:v2','jobs:v2','nginx:stable','postgres:16','redis:7','jobs:v2','app:v2'][i],ports:i===2?'0.0.0.0:443->443/tcp':''})),
  processes:['node','postgres','redis-server','worker','nginx','sshd','python3','containerd','systemd','dockerd','cron','journald'].map((name,i)=>({pid:1067+i,user:i<4?'deploy':'root',name,state:i===0?'R':'S',cpu:15/(i+1),mem:10/(i+1),rss:1048576/(i+1),elapsed:'4-03:21:05'}))
};
while(rows.processes.length<30)rows.processes.push({...rows.processes.at(-1),pid:1067+rows.processes.length});
for(const [panel,data] of Object.entries(rows)){
  await page.click('[data-panel='+panel+']');
  assert.deepStrictEqual(await page.evaluate(()=>msg.at(-1)),{action:'inspect',id:1,panel});
  await page.evaluate((panel,rows)=>receive({type:'inventory',id:1,panel,data:{rows,total:2600,page:0,pages:1}}),panel,data);
  await snap(panel+'-v3');
  if(panel==='mounts'){
    assert.equal(await page.$$eval('#recordTable tbody tr',rows=>rows.length),3);
    await page.click('#virtual');
    assert.equal(await page.$$eval('#recordTable tbody tr',rows=>rows.length),4);
  }
  if(panel==='docker'){
    await page.type('#recordFilter','nginx');
    assert.equal(await page.$$eval('#recordTable tbody tr',rows=>rows.length),1);
    await page.evaluate(()=>receive({type:'inventory',id:1,panel:'docker',error:'无权访问'}));
    assert.equal(await page.$eval('#recordEmpty',e=>e.textContent),'无权访问');
  }
  if(panel==='processes'){
    assert.equal(await page.$$eval('#recordTable tbody tr',a=>a.length),30);
    assert((await page.$eval('#recordCount',n=>n.textContent)).includes('前 30 / 共 2600'));
    await page.click('#recordTable th:nth-child(5) button');
    assert(await page.evaluate(()=>msg.at(-1).query.ascending));
    await page.type('#recordFilter','root');
    assert.deepStrictEqual(await page.evaluate(()=>msg.at(-1)),{action:'processView',id:1,query:{needle:'root',sort:'cpu',ascending:true,page:0}});
    await page.evaluate(rows=>receive({type:'inventory',panel:'processes',id:1,cached:true,data:{rows:rows.reverse(),total:2600,matches:31,filtered:true,page:0,pages:2}}),data);
    assert.equal(await page.$eval('#recordTable td',e=>e.textContent),'1096');
    await page.click('#nextPage');
    assert.equal(await page.evaluate(()=>msg.at(-1).query.page),1);
    await page.evaluate(row=>receive({type:'inventory',panel:'processes',id:1,cached:true,data:{rows:[row],total:2600,matches:31,filtered:true,page:1,pages:2}}),data[4]);
    assert(await page.$eval('#nextPage',b=>b.disabled));
    assert.equal(await page.$$eval('#recordTable tbody tr',a=>a.length),1);
  }
}
await page.click('#overview [data-close]');
await page.click('[data-open-panel=docker]');
assert.equal(await page.evaluate(()=>msg.at(-1).panel),'docker');

assert(!errors.length);
console.log('UI smoke test passed');
}finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
