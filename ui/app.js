'use strict';
const $ = id => document.getElementById(id);
const all = selector => [...document.querySelectorAll(selector)];
const post = (action, data = {}) => window.ipc.postMessage(JSON.stringify({action, ...data}));
const icon = name => '<svg class="icon" aria-hidden="true"><use href="#i-'+name+'"></use></svg>';
const on = (id,fn) => $(id).onclick = fn;
const text = (id,content) => $(id).textContent = content;
all('[data-i]').forEach(i=>i.outerHTML=icon(i.dataset.i));

const sessions=new Map(), drafts=new Map();
let current=null, opening=null, timer, profiles=[], selected=-1, protocol='ssh',useKey=false;
let modelConfig={}, chat=null, ids=[], testing=false;
const ai=(op,data={})=>post('ai',{request:{op,...data}});
const nameOf=p=>p.name||p.host;
const address=p=>p.user+'@'+p.host+':'+p.port;
const same=(a,b)=>a.protocol===b.protocol&&a.user===b.user&&a.port===b.port&&a.host.toLowerCase()===b.host.toLowerCase();
const matches=other=>ids.join(',')===other.join(',');
const session=(s,action,data={})=>post(action,{id:s.id,...data});
function el(tag,cls='',value=''){
  const element=document.createElement(tag);
  element.className=cls;
  element.textContent=value;
  return element;
}
function toast(message) {
  clearTimeout(timer);
  text('toast',message);
  $('toast').hidden=false;
  timer=setTimeout(()=>$('toast').hidden=true,5500);
}
function ask(title,body,yes,callback,code=''){
  const modal=$('confirm');
  text('promptTitle',title);
  text('promptBody',body);
  text('fingerprint',code);
  text('yes',yes);
  modal.onclose=()=>callback(modal.returnValue==='yes');
  on('yes',()=>modal.close('yes'));
  on('no',()=>modal.close('no'));
  modal.returnValue='no';
  modal.showModal();
}
function auth(key){
  useKey=key;
  $('passwordOption').hidden=key;
  $('savePassword').checked=false;
  $('keyRow').hidden=!key;
  authLabels(key);
  $('secret').value='';
  $('secret').type='password';
  $('eye').innerHTML=icon('eye');
}
function authLabels(key){
  $('auth').innerHTML=icon(key?'lock-keyhole':'key-round')+(key?tr('使用密码'):tr('使用私钥'));
  text('secretLabel',key?tr('私钥与口令'):tr('密码'));
  $('secret').placeholder=key?tr('私钥口令（未加密可留空）'):tr('输入登录密码');
}
function choose(type){
  protocol=type;
  const ssh=type==='ssh';
  $('ssh').classList.toggle('selected',ssh);
  $('ftp').classList.toggle('selected',!ssh);
  $('port').value=ssh?22:21;
  $('auth').hidden=!ssh;
  auth(false);
  featureLabels(ssh);
}
function featureLabels(ssh){
  const descriptions=ssh?[
    ['terminal',tr('交互式终端'),tr('通过 SSH 运行命令，管理服务器')],
    ['folder-open',tr('SFTP 文件传输'),tr('复用 SSH 连接，上传和下载文件')],
    ['activity',tr('实时监控'),tr('查看 Linux 资源用量与网络流量')]
  ]:[
    ['folder-open',tr('FTP 目录浏览'),tr('查看文件大小与修改时间')],
    ['arrow-down',tr('文件传输'),tr('使用被动模式上传和下载文件')],
    ['triangle-alert',tr('明文连接'),tr('仅在可信网络使用，优先选择 SFTP')]
  ];
  $('features').innerHTML=descriptions.map(([i,t,d])=>'<div class="feature '+(i==='triangle-alert'?'warn':'')+'"><b>'+icon(i)+'</b><div><strong>'+t+'</strong><p>'+d+'</p></div></div>').join('');
}
function size(bytes){
  if(bytes==null) return '—';
  const i=Math.min(4,Math.max(0,Math.floor(Math.log(Math.max(1,bytes))/Math.log(1024))));
  return (bytes/1024**i).toFixed(i?1:0)+' '+['B','KB','MB','GB','TB'][i];
}

function waitForConnection(waiting){
  $('fields').disabled=waiting;
  $('cancel').hidden=!waiting;
  $('status').className=waiting?'wait':'';
  $('status').lastElementChild.textContent=waiting?tr('连接中…'):tr('未连接');
  if(!waiting) opening=null;
}
function login(index=-1){
  if(opening)return toast(tr('请先等待或取消连接'));
  const p=profiles[index];
  selected=index;
  $('form').reset();
  choose(p?.protocol||'ssh');
  if(p){
    $('alias').value=p.name;
    for(const key of ['host','user','port','key']) $(key).value=p[key];
    auth(!!p.key);
    $('savePassword').checked=p.login_pin!=null&&!p.key;
  }
  text('title',p?tr('连接服务器'):tr('新建连接'));
  show(null);
  $(p?'secret':'host').focus();
}
function openProfile(i){
  if(opening||$('fields').disabled)return;
  const p=profiles[i];
  login(i);
  if(p.login_pin==null||p.key)return;
  const connect=()=>{
    waitForConnection(true);
    post('reconnect',{profile:p});
  };
  if(p.protocol==='ftp')confirmFtp(connect);
  else connect();
}
function confirmFtp(connect){
  ask(tr('连接 FTP'),tr('普通 FTP 明文传输密码和内容。请确认当前网络可信。'),tr('继续连接'),ok=>{if(ok)connect()});
}
function managePassword(p,i,s){
  const modal=$('passwordDialog');
  text('passwordHost',p.protocol.toUpperCase()+' · '+address(p));
  text('passwordHelp',s?tr('保存到 {{VAULT}}，供下次连接使用。此处输入的密码不会立即验证，也不会更改服务器密码。'):tr('可以手动登录并更新密码，也可以只移除钥匙串中的密码。'));
  $('passwordField').hidden=!s;
  $('newPassword').disabled=!s;
  $('newPassword').value='';
  $('forgetPassword').hidden=p.login_pin==null;
  text('applyPassword',s?tr('保存密码'):tr('手动登录'));
  $('passwordForm').onsubmit=e=>{
    e.preventDefault();
    if(s)session(s,'savePassword',{password:$('newPassword').value});
    else if(profiles[i]===p)login(i);
    modal.close();
  };
  on('forgetPassword',()=>{
    modal.close();
    post('forgetPassword',{profile:p});
  });
  modal.onclose=()=>{$('newPassword').value=''};
  modal.showModal();
  if(s)$('newPassword').focus();
  else $('applyPassword').focus();
}
$('save').onchange=()=>{if(!$('save').checked)$('savePassword').checked=false};
$('savePassword').onchange=()=>{if($('savePassword').checked)$('save').checked=true};
function renderNav(){
  const filter=$('filter').value.toLowerCase();
  $('profiles').replaceChildren();
  const rows=profiles.map((p,i)=>({p,i,s:[...sessions.values()].find(s=>same(p,s.profile))}));
  for(const s of sessions.values())if(!rows.some(row=>row.s===s))rows.push({p:s.profile,i:-1,s});
  text('count',rows.length);
  rows.forEach(({p,i,s})=>{
    if(!(nameOf(p)+' '+address(p)).toLowerCase().includes(filter))return;
    const row=el('div','profile'+((current?current===s:selected>=0&&selected===i)?' active':''));
    row.innerHTML='<button>'+icon(p.protocol==='ssh'?'square-terminal':'folder')+'<span></span></button>';
    const name=row.querySelector('span');
    name.textContent=nameOf(p);
    name.append(el('small','',address(p)));
    row.firstChild.title=address(p);
    row.firstChild.onclick=()=>s?show(s):openProfile(i);
    if((s&&!s.profile.key)||p.login_pin!=null){
      const key=el('button','managePassword'+(p.login_pin!=null?' stored':''));
      key.innerHTML=icon('key-round');
      key.title=p.login_pin!=null?tr('已记住密码 · 管理登录密码'):tr('保存登录密码');
      key.onclick=()=>managePassword(p,i,s);
      row.append(key);
    }
    if(s)row.append(el('b','lamp'));
    else {
      let remove=el('button','remove');
      remove.title=tr('移除连接');
      remove.innerHTML=icon('trash-2');
      remove.onclick=()=>ask(tr('移除连接'),tr('移除「')+nameOf(p)+tr('」及已保存的登录密码？主机指纹、备注和对话将保留。'),tr('移除'),ok=>{
        if(ok && profiles[i]===p){selected=-1;post('forget',{profile:p})}
      });
      row.insertBefore(remove,row.querySelector('.managePassword'));
    }
    $('profiles').append(row);
  });
  $('empty').hidden=!!$('profiles').children.length;
  text('empty',filter?tr('无匹配的服务器'):tr('暂无连接'));
  $('tabsBar').hidden=!sessions.size;
  $('tabs').replaceChildren();
  for(const s of sessions.values()){
    const t=el('div','tab'+(current===s?' active':''));
    t.innerHTML='<button>'+icon(s.term?'terminal':'folder')+'<span></span></button><button class="closeTab" title="'+tr('断开连接')+'">'+icon('x')+'</button>';
    t.firstChild.title=address(s.profile);
    t.querySelector('span').textContent=nameOf(s.profile);
    t.firstChild.onclick=()=>show(s);
    t.lastChild.onclick=()=>ask(tr('断开连接'),tr('结束 ')+address(s.profile)+tr(' 的会话？相关 AI 请求将停止。')+(s.busy?tr('进行中的文件传输将中断。'):''),tr('断开'),ok=>{if(ok)session(s,'disconnect')});
    $('tabs').append(t);
  }
  document.querySelector('.tab.active')?.scrollIntoView({inline:'nearest',block:'nearest'});
}
$('filter').oninput=renderNav;
on('new',()=>login());
on('addTab',()=>login());
on('auth',()=>auth(!useKey));
on('pick',()=>post('pickKey'));
on('ssh',()=>{if(protocol!=='ssh')choose('ssh')});
on('ftp',()=>{if(protocol!=='ftp')choose('ftp')});
on('eye',()=>{
  const reveal=$('secret').type==='password';
  $('secret').type=reveal?'text':'password';
  $('eye').innerHTML=icon(reveal?'eye-off':'eye');
});
on('cancel',()=>{if(opening)post('disconnect',{id:opening.id})});
$('form').onsubmit=e=>{
  e.preventDefault();
  if(opening || $('fields').disabled)return;
  if($('savePassword').checked&&!$('secret').value)return toast(tr('请输入需要保存的密码'));
  if(useKey && !$('key').value)return toast(tr('请先选择私钥'));
  const profile={name:$('alias').value.trim(),host:$('host').value.trim().replace(/^\[(.*)\]$/,'$1'),
    port:Number($('port').value),user:$('user').value.trim(),protocol,key:useKey?$('key').value:''};
  const connect=()=>{
    $('toast').hidden=true;
    waitForConnection(true);
    post('connect',{profile,password:$('secret').value,save:$('save').checked,remember:$('savePassword').checked});
    $('secret').value='';
  };
  if(protocol==='ftp')confirmFtp(connect);
  else connect();
};
function connected(info){
  if(opening?.id!==info.id)return;
  const s={...opening,path:'',history:[],entries:[],filter:'',busy:false,transfer:'',status:'',sort:'name',order:1};
  waitForConnection(false);
  if(s.profile.protocol==='ssh'){
    s.mount=el('div','terminal');
    $('terminals').append(s.mount);
    s.term=new Terminal({cols:100,rows:26,cursorBlink:true,scrollback:6000,fontFamily:'Menlo, monospace',fontSize:prefs.terminalSize,lineHeight:1.2,theme:{background:'#ffffff',foreground:'#192638',cursor:'#2c65e4',selectionBackground:'#bdd7ff',blue:'#1b57b6',green:'#00845b',brightGreen:'#128448',yellow:'#af6b08',brightYellow:'#a55a00',white:'#63728b',brightWhite:'#273553',cyan:'#147f98',brightCyan:'#107d82'}});
    s.fit=new FitAddon.FitAddon();
    s.term.loadAddon(s.fit);
    s.term.onData(data=>session(s,'input',{data}));
    s.term.onResize(({cols,rows})=>session(s,'resize',{cols,rows}));
  }
  sessions.set(s.id,s);
  show(s);
  list(s,'.');
}
function resizeTerm(){
  if(current?.term?.element && $('terminals').clientHeight>50)current.fit.fit();
}
new ResizeObserver(resizeTerm).observe($('terminals'));
function show(s){
  if(opening)return toast(tr('请先等待或取消连接'));
  if(s && !sessions.has(s.id))return;
  current=s;
  $('workspace').hidden=!s;
  $('login').hidden=!!s;
  $('monitor').hidden=!s?.term;
  $('toggleFiles').hidden=!s?.term;
  $('center').hidden=!s?.term;
  $('workspace').classList.toggle('ftp',!s?.term);
  $('workspace').classList.toggle('collapsed',!!s?.term && !!s.hideFiles);
  $('center').className='';
  for(const other of sessions.values())if(other.mount)other.mount.hidden=other!==s;
  renderNav();
  selectScope(s?.term?[s.id]:[]);
  if(!s)return;
  text('fileTitle',s.term?tr('远程文件 · SFTP'):tr('远程文件 · FTP'));
  $('fileFilter').hidden=!s.filter;
  $('fileFilter').value=s.filter;
  renderFiles(s);
  if(!s.term)return;
  text('shellName',address(s.profile));
  if(!s.term.element)s.term.open(s.mount);
  resizeTerm();
  s.term.focus();
  drawStats(s);
}
on('clear',()=>{current.term.clear();current.term.focus()});
on('toggleFiles',()=>{
  current.hideFiles=!current.hideFiles;
  $('workspace').classList.toggle('collapsed',current.hideFiles);
});
on('expandShell',()=>$('center').classList.toggle('fullShell'));
on('expandChat',()=>$('center').classList.toggle('fullChat'));
$('grip').onpointerdown=e=>{
  const box=$('center').getBoundingClientRect();
  e.preventDefault();
  $('grip').setPointerCapture(e.pointerId);
  $('grip').onpointermove=ev=>{
    const height=Math.max(190,Math.min(box.height-200,box.bottom-ev.clientY));
    $('center').style.setProperty('--chatHeight',100*height/box.height+'%');
  };
};
$('grip').onlostpointercapture=()=>$('grip').onpointermove=null;
function closeSession(v){
  if(opening?.id===v.id){
    if($('confirm').open)$('confirm').close('no');
    waitForConnection(false);
  }
  const s=sessions.get(v.id);
  if(s){
    sessions.delete(s.id);
    s.term?.dispose();
    s.mount?.remove();
    if(current===s){
      for(const d of all('dialog[open]'))if(!['config','rulesDialog','settings'].includes(d.id))d.close('no');
      const other=[...sessions.values()].at(-1);
      if(other)show(other);else login();
    }else{
      if(ids.includes(s.id)){
        for(const d of all('#noteDialog[open],#chooseTargets[open],#confirm[open]'))d.close('no');
        selectScope([current.id]);
      }
      renderNav();
    }
    for(const key of drafts.keys())if(key.split(',').includes(String(s.id)))drafts.delete(key);
  }
  if(v.error)toast((s?nameOf(s.profile)+' · ':'')+v.error);
}
const charts=()=>[['cpu','CPU','#316fe9'],['mem',tr('内存'),'#8254d9'],['disk',tr('磁盘'),'#029475'],['net',tr('网络'),'#3174dc']];
function graph(history,key,color,max){
  const points=[];
  history.forEach((s,i)=>{
    if(s[key]!=null)points.push([198-(history.length-1-i)*196/39,48-45*Math.min(1,s[key]/max)]);
  });
  if(!points.length)return '';
  const [x,y]=points.at(-1);
  const pts=points.map(p=>p.join(',')).join(' ');
  return '<polygon fill="'+color+'" opacity=".08" points="'+points[0][0]+',50 '+pts+' '+x+',50"/><polyline fill="none" stroke="'+color+'" vector-effect="non-scaling-stroke" stroke-width="1.6" points="'+pts+'"/><circle r="2.3" cx="'+x+'" cy="'+y+'" fill="'+color+'"/>';
}
function drawStats(s){
  const last=s.statsError?null:s.history.at(-1);
  const mini=$('charts'),large=$('largeCharts');
  mini.replaceChildren();large.replaceChildren();
  for(const [key,label,color] of charts()){
    const card=el('div','stat '+key);
    const detail=el('small');
    let value='—',svg='';
    if(last){
      if(key==='net'){
        const max=Math.max(1,...s.history.flatMap(v=>[v.rx||0,v.tx||0]));
        value='';
        svg=graph(s.history,'rx',color,max)+graph(s.history,'tx','#e99535',max);
        detail.textContent=tr('所有非回环网卡 · 包含虚拟网卡');
      }else{
        if(last[key]!=null)value=last[key].toFixed(1)+'%';
        svg=graph(s.history,key,color,100);
        detail.textContent=key==='cpu'?tr('负载 ')+last.load:size(last[key+'Used']*1024)+' / '+size(last[key+'Total']*1024);
      }
    }
    card.innerHTML='<span>'+label+'</span><svg viewBox="0 0 200 52" preserveAspectRatio="none">'+svg+'</svg>';
    card.append(el('b','',value));
    if(key==='net'){
      card.lastChild.replaceChildren(el('span','down',tr('↓ 下行 ')+rate(last?.rx)),el('span','up',tr('↑ 上行 ')+rate(last?.tx)));
    }
    const big=card.cloneNode(true);big.append(detail);large.append(big);
    mini.append(card);
    {
      const page={disk:'mounts',net:'network',cpu:'cpu',mem:'memory'}[key];
      for(const node of [card,big]){
        node.setAttribute('role','button');node.tabIndex=0;
        node.title={cpu:tr('查看各核心使用率与趋势'),mem:tr('查看内存使用趋势'),disk:tr('查看磁盘挂载'),net:tr('查看各网卡上下行速率')}[key];
        node.onclick=()=>openPanel(page);
        node.onkeydown=e=>{if(e.key==='Enter'||e.key===' '){e.preventDefault();openPanel(page)}};
      }
    }
  }
  text('system',address(s.profile)+' · '+(last?.system||tr('等待采样')));
  const t=last?.uptime;
  s.uptimeText=s.statsError||(last?tr('已运行 ')+Math.floor(t/86400)+tr(' 天 ')+Math.floor(t%86400/3600)+tr(' 小时 ')+Math.floor(t%3600/60)+tr(' 分 · 每 3 秒采集'):tr('正在读取运行数据…'));
  text('statsNote',s.statsError?tr('监控不可用 · 20 秒后重试'):last?tr('更新于 ')+last.at:tr('等待 Linux 采样…'));
  if($('overview').open && !detailPanel())renderPanel();
}
initPanels();
function fileBusy(s,busy,status){
  s.busy=busy;s.status=status;
  if(s!==current)return;
  all('#files button,#path').forEach(b=>b.disabled=busy);
  $('upload').disabled=busy||!s.path;
  text('fileStatus',status);
}
function list(s,path){
  if(s.busy)return;
  s.transfer='';
  fileBusy(s,true,tr('正在读取目录…'));
  session(s,'list',{path:path||'/'});
}
function move(s,action,name){
  if(s.busy)return;
  s.transfer=action;
  fileBusy(s,true,s.transfer==='upload'?tr('准备上传…'):tr('准备下载…'));
  session(s,action,{path:s.path,name});
}
on('up',()=>list(current,current.path.slice(0,current.path.lastIndexOf('/'))||'/'));
on('refresh',()=>list(current,current.path||'.'));
on('upload',()=>move(current,'upload'));
on('searchFile',()=>{
  const input=$('fileFilter');input.hidden=!input.hidden;
  input.value=current.filter='';
  if(!input.hidden)input.focus();
  renderFiles(current);
});
$('fileFilter').oninput=e=>{current.filter=e.target.value;renderFiles(current)};
$('pathForm').onsubmit=e=>{e.preventDefault();list(current,$('path').value)};
for(const key of ['name','size'])on(key==='name'?'sortName':'sortSize',()=>{
  current.order=current.sort===key?-current.order:1;
  current.sort=key;renderFiles(current);
});
function renderFiles(s){
  if(s!==current)return;
  $('path').value=s.path||'.';
  $('entries').replaceChildren();
  const rows=s.entries.filter(f=>f.name.toLowerCase().includes(s.filter.toLowerCase()));
  rows.sort((a,b)=>Number(b.dir)-Number(a.dir)||s.order*(s.sort==='name'?a.name.localeCompare(b.name,prefs.language,{numeric:true}):a.size-b.size));
  for(const f of rows){
    const row=$('entries').insertRow();
    const name=el(f.dir?'button':'div','entry'+(f.dir?' dir':''));
    name.innerHTML=icon(f.dir?'folder':f.link?'cable':'file-text')+'<span></span>';
    name.lastChild.textContent=f.name;
    name.title=f.name+(f.modified?tr('\n修改于 ')+new Date(f.modified*1000).toLocaleString(prefs.language):'');
    row.insertCell().append(name);
    row.insertCell().textContent=f.dir?'—':size(f.size);
    const actions=row.insertCell();
    if(f.dir)name.onclick=()=>list(s,s.path.replace(/\/$/,'')+'/'+f.name);
    else{
      const download=el('button');
      download.title=tr('下载 ')+f.name;
      download.innerHTML=icon('download');
      download.onclick=()=>move(s,'download',f.name);
      actions.append(download);
    }
  }
  text('noFiles',s.path?(s.filter?tr('没有匹配的文件'):tr('此目录为空')):'');
  $('noFiles').hidden=!!rows.length;
  fileBusy(s,s.busy,s.status);
}

function configure(){
  const c=modelConfig.config||{};
  $('endpoint').value=c.endpoint||'';
  $('model').value=c.model||'';
  $('apiKey').value='';
  $('apiKey').placeholder=modelConfig.hasKey?tr('已配置 · 留空保留原密钥'):tr('无鉴权的本地模型可留空');
  $('remember').checked=!!c.remember;
  $('persist').checked=!!c.persist;
  $('clearKey').checked=false;
  $('clearKeyLabel').hidden=!modelConfig.hasKey;
  updateRuleMode();
  text('configStatus','');
  $('config').showModal();
}
all('[data-close]').forEach(b=>b.onclick=()=>b.closest('dialog').close());
function updateRuleMode(){
  text('promptMode',modelConfig.prompt===modelConfig.defaultPrompt?tr('默认'):tr('自定义'));
  $('editPrompt').disabled=!modelConfig.defaultPrompt;
}
function countRules(){
  text('ruleCount',$('prompt').value.length+' / 16000');
  text('ruleStatus','');
  $('savePrompt').disabled=!$('prompt').value.trim();
}
$('prompt').oninput=countRules;
on('editPrompt',()=>{
  $('prompt').value=modelConfig.prompt;
  text('protocol',modelConfig.protocol);
  $('protocolDetails').open=false;
  $('prompt').readOnly=false;
  $('resetPrompt').disabled=false;
  countRules();
  $('rulesDialog').showModal();
  $('prompt').scrollTop=0;
});
on('resetPrompt',()=>{
  $('prompt').value=modelConfig.defaultPrompt;
  $('prompt').scrollTop=0;
  countRules();
  text('ruleStatus',tr('已载入默认规范，保存后生效。'));
});
on('savePrompt',()=>{
  const prompt=$('prompt').value.trim();
  if(!prompt)return;
  $('savePrompt').disabled=$('resetPrompt').disabled=$('prompt').readOnly=true;
  text('ruleStatus',tr('正在保存…'));
  ai('savePrompt',{prompt});
});
on('configure',openSettings);
on('modelSettings',configure);
on('modelButton',configure);
$('config').onclose=()=>{$('apiKey').value='';testing=false};
$('clearKey').onchange=()=>{if($('clearKey').checked){$('remember').checked=false;$('apiKey').value=''}};
function saveModel(test){
  if(!$('configForm').reportValidity())return;
  testing=test;
  text('configStatus',tr('正在保存…'));
  ai('save',{config:{endpoint:$('endpoint').value.trim(),model:$('model').value.trim(),
      remember:$('remember').checked,persist:$('persist').checked},
      key:$('apiKey').value,clear:$('clearKey').checked});
}
on('test',()=>saveModel(true));
$('configForm').onsubmit=e=>{e.preventDefault();saveModel(false)};
function describeModel(){
  const c=modelConfig.config;
  text('modelName',c?.model||tr('配置模型'));
  $('modelButton').title=c?.endpoint||tr('配置模型');
  let destination='';
  if(c?.endpoint){try{destination=new URL(c.endpoint).host}catch{toast(tr('模型地址无效，请重新配置'))}}
  text('disclosure',destination?tr('所选主机上下文 → ')+destination:tr('请先配置模型 · 支持本地服务'));
  $('disclosure').title=tr('发送所选主机的名称、登录身份、运行指标、备注及相关对话。不会自动发送终端和文件内容。');
}
function selectScope(list){
  if(ids.length)drafts.set(ids.join(','),$('question').value);
  ids=list.slice().sort((a,b)=>a-b);
  chat=null;
  $('question').value=drafts.get(ids.join(','))||'';
  $('messages').replaceChildren();
  if(!ids.length)return;
  targetLabels();
  $('send').disabled=true;
  ai('read',{ids});
}
function targetLabels(){
  const names=ids.map(id=>nameOf(sessions.get(id).profile));
  text('targetLabel',names.length===1?names[0]:names.length+tr(' 台 · ')+names.join(english()?', ':'、'));
  $('targets').title=ids.map(id=>address(sessions.get(id).profile)).join('\n');
}
on('targets',()=>{
  $('chooseTargets').querySelector('p').textContent=tr('Agent 会合并所选主机的独立上下文。每个主机组合拥有单独的对话。');
  $('targetList').replaceChildren();
  for(const s of sessions.values()){
    if(!s.term)continue;
    const label=el('label','target');
    const box=el('input');box.type='checkbox';box.value=s.id;box.checked=ids.includes(s.id);
    const title=el('span','',nameOf(s.profile)+(s===current?tr(' · 当前终端'):''));
    title.append(el('small','',address(s.profile)));
    label.append(box,title);$('targetList').append(label);
  }
  $('chooseTargets').showModal();
});
on('only',()=>{$('chooseTargets').close();selectScope([current.id])});
on('applyTargets',()=>{
  const list=all('#targetList :checked').map(box=>Number(box.value)).filter(id=>sessions.has(id));
  if(!list.length||list.length>12){$('chooseTargets').querySelector('p').textContent=tr('请勾选 1 到 12 台在线主机。');return}
  $('chooseTargets').close();selectScope(list);
});
on('notes',()=>{
  if(!chat)return;
  $('noteHost').replaceChildren(...chat.notes.map(n=>new Option(n.name,n.id)));
  const noteDrafts=new Map(chat.notes.map(n=>[n.id,n.text||'']));
  $('noteText').oninput=()=>noteDrafts.set(Number($('noteHost').value),$('noteText').value);
  $('noteHost').onchange=()=>{$('noteText').value=noteDrafts.get(Number($('noteHost').value))||''};
  $('noteHost').onchange();
  $('noteDialog').showModal();
});
on('saveNote',()=>ai('note',{id:Number($('noteHost').value),text:$('noteText').value}));
on('clearChat',()=>ask(tr('清空当前对话'),tr('仅删除当前主机或当前主机组合的对话记录，服务器备注将保留。'),tr('清空'),ok=>{if(ok)ai('clear',{ids})}));
$('quote').onmousedown=e=>e.preventDefault();
on('quote',()=>{
  if(!ids.includes(current.id))return toast(tr('请先将当前终端加入 AI 目标'));
  const selected=current.term.getSelection();
  if(!selected)return toast(tr('请先在终端中选中要引用的文字'));
  const q=$('question');
  const value=q.value+'\n['+nameOf(current.profile)+tr(' · 终端选段]\n')+selected+'\n';
  if(value.length>6000)return toast(tr('选段过长，请缩小范围'));
  q.value=value;
  $('center').classList.remove('fullShell');
  q.focus();toast(tr('已加入草稿，发送前请检查敏感信息'));
});
// Model text is untrusted. Only markdown-it emits markup. Links and images remain inert.
const markdown=window.markdownit({html:false,linkify:false,breaks:true,typographer:false});
markdown.renderer.rules.image=(tokens,i)=>markdown.utils.escapeHtml(tokens[i].content);
markdown.renderer.rules.link_open=(tokens,i)=>'<span class="mdLink" title="'+markdown.utils.escapeHtml(tokens[i].attrGet('href')||'')+'">';
markdown.renderer.rules.link_close=()=>'</span>';
function renderMarkdown(box,source){
  try{
    box.innerHTML=markdown.render(source);
  }catch{
    box.textContent=source;
    return;
  }
  box.classList.add('markdown');
  for(const table of box.querySelectorAll('table')){
    const scroll=el('div','mdScroll');
    table.replaceWith(scroll);
    scroll.append(table);
  }
  for(const pre of box.querySelectorAll('pre')){
    const code=pre.querySelector('code');
    if(!code)continue;
    const lang=code.className.replace(/^language-/,'')||tr('代码');
    const frame=el('div','codeFrame'),bar=el('div','codeBar');
    const copy=el('button','',tr('复制'));
    copy.onclick=async()=>{
      try{
        if(navigator.clipboard?.writeText)await navigator.clipboard.writeText(code.textContent);
        else{
          const selection=window.getSelection();
          selection.selectAllChildren(code);
          if(!document.execCommand('copy'))throw new Error('copy');
          selection.removeAllRanges();
        }
        copy.textContent=tr('已复制');
      }catch{
        window.getSelection().selectAllChildren(code);
        copy.textContent=navigator.platform.startsWith('Mac')?tr('请按 ⌘C'):tr('请按 Ctrl+C');
      }
      setTimeout(()=>copy.textContent=tr('复制'),1700);
    };
    pre.replaceWith(frame);
    bar.append(el('span','',lang),copy);
    frame.append(bar,pre);
  }
}

function bubble(type,body){
  const p=el('div','message '+type);
  if(type==='answer'){
    const avatar=el('b','avatar');avatar.innerHTML=icon('sparkles');p.append(avatar);
  }
  const content=el('div','body',body);
  if(type==='answer')renderMarkdown(content,body);
  p.append(content);
  $('messages').append(p);
  return p;
}
function showChat(v){
  if(!matches(v.ids))return;
  chat=v;
  const m=$('messages');
  m.replaceChildren();
  const job=v.job;
  $('send').disabled=false;
  $('clearChat').disabled=!!job||!v.turns.length;
  $('send').innerHTML=icon(job?'square':'arrow-up');
  $('send').title=job?tr('停止请求'):tr('发送 · Enter，换行 · Shift + Enter');
  if(!v.turns.length && !job){
    const intro=el('div','greeting');
    const logo=el('b','avatar');logo.innerHTML=icon('sparkles');
    const welcome=el('div');
    welcome.append(el('strong','',ids.length>1?tr('已载入 ')+ids.length+tr(' 台服务器的独立上下文'):tr('已载入当前服务器上下文')));
    const suggestions=el('div','suggestions');
    for(const msg of [ids.length>1?tr('对比各主机负载'):tr('分析运行状态'),tr('检查磁盘空间'),tr('排查内存压力')]){
      const b=el('button','',msg);b.onclick=()=>{$('question').value=msg;$('question').focus()};
      suggestions.append(b);
    }
    welcome.append(suggestions);intro.append(logo,welcome);m.append(intro);
  }
  for(const t of v.turns){
    bubble('me',t.question);
    bubble('answer',t.answer);
  }
  if(job){
    bubble('me',job.question);
    const review=job.review;
    if(review?.checks){
      bubble('answer',review.answer);
      const card=el('div','review');
      card.append(el('strong','',tr('确认只读检查 · 结果将发给当前模型')));
      for(const check of review.checks){
        card.append(el('div','',check.host+' · '+check.reason),el('code','',check.command));
      }
      const accept=el('button','primary',tr('同意执行并发送结果')),reject=el('button','',tr('取消'));
      accept.onclick=()=>{accept.disabled=true;ai('approve',{run:job.run})};
      reject.onclick=()=>ai('cancel',{run:job.run});
      card.append(accept,reject);m.append(card);
    }else bubble('answer',review?.running?tr('正在检查并汇总结果…'):tr('正在分析所选主机…'));
  }
  m.scrollTop=m.scrollHeight;
}
function sendChat(){
  if(chat?.job)return ai('cancel',{run:chat.job.run});
  if(!modelConfig.config?.model)return configure();
  const message=$('question').value.trim();
  if(!message || !chat || $('send').disabled)return;
  $('send').disabled=true;
  ai('send',{ids,text:message});
}
on('send',sendChat);
$('question').onkeydown=e=>{
  if(e.key==='Enter'&&!e.shiftKey&&!e.isComposing&&e.keyCode!==229){
    e.preventDefault();
    if(!chat?.job)sendChat();
  }
};
function modelEvent(v){
  switch(v.type){
    case 'promptSaved':
      modelConfig.prompt=v.prompt;
      updateRuleMode();
      $('rulesDialog').close();
      text('configStatus',tr('操作规范已单独保存，下次提问生效。'));
      break;
    case 'settings':
      modelConfig=v;describeModel();updateRuleMode();
      if(v.saved){
        $('apiKey').value='';
        $('apiKey').placeholder=v.hasKey?tr('已配置 · 留空保留原密钥'):tr('无鉴权的本地模型可留空');
        $('clearKeyLabel').hidden=!v.hasKey;
        $('clearKey').checked=false;
        if(testing){ai('test');testing=false}
        else{$('config').close();toast(tr('已保存模型设置'))}
      }break;
    case 'testing':text('configStatus',tr('正在测试模型…'));$('test').disabled=true;break;
    case 'tested':text('configStatus',v.error||tr('测试成功，模型已响应'));$('test').disabled=false;break;
    case 'noteSaved':$('noteDialog').close();toast(tr('已保存该主机的备注'));ai('read',{ids});break;
    case 'chat':showChat(v);break;
    case 'chatChanged':
      if(v.warning)toast(v.warning);
      if(v.error)toast(v.error);
      if(matches(v.ids)){
        if(v.started)$('question').value='';
        if(v.retry&&!$('question').value)$('question').value=v.retry;
        ai('read',{ids});
      }else{
        if(v.started)drafts.delete(v.ids.join(','));
        if(v.retry)drafts.set(v.ids.join(','),v.retry);
        if(v.review||v.finished)toast(v.ids.map(id=>nameOf(sessions.get(id).profile)).join('、')+(v.review?tr(' · 等待确认检查'):tr(' · 已收到回复')));
      }break;
    case 'aiError':
      if($('rulesDialog').open){
        $('savePrompt').disabled=$('resetPrompt').disabled=$('prompt').readOnly=false;
        text('ruleStatus',v.message);
      }else if($('config').open){text('configStatus',v.message);$('test').disabled=false;testing=false}
      else toast(v.message);
      $('send').disabled=false;break;
  }
}
window.receive=v=>{
  for(const key of ['error','message','warning']){
    if(typeof v[key]==='string')v[key]=errorLabel(v[key]);
  }
  const s=sessions.get(v.id);
  switch(v.type){
    case 'preferences':applyPreferences(v.preferences,v.saved);break;
    case 'profiles':profiles=v.items;renderNav();break;
    case 'passwordSaved':
      if(!current)$('savePassword').checked=false;
      toast(v.saved?tr('密码已保存到 {{VAULT}}'):tr('已移除登录密码'));break;
    case 'key':$('key').value=v.path;break;
    case 'opening':opening=v;break;
    case 'trust':
      if(opening?.id!==v.id)return;
      ask(tr('确认服务器指纹'),tr('首次连接 ')+address(opening.profile)+tr('。请与管理员核对 SHA-256 指纹。'),tr('信任并连接'),accept=>{
        if(opening?.id===v.id)post(accept?'trust':'disconnect',{id:v.id,accept});
      },v.fingerprint);break;
    case 'connected':connected(v);break;
    case 'closed':closeSession(v);break;
    case 'output':s?.term.write(Uint8Array.from(atob(v.bytes),c=>c.charCodeAt(0)));break;
    case 'inventory':if(s)inventoryReply(s,v);break;
    case 'stats':{
      if(!s)return;
      const d=v.data;
      s.statsError='';
      s.history.push({...d,memUsed:d.mem,diskUsed:d.disk,mem:100*d.mem/d.memTotal,disk:100*d.disk/d.diskTotal,at:new Date().toLocaleTimeString(prefs.language,{hour12:false})});
      if(s.history.length>40)s.history.shift();
      if(s===current)drawStats(s);
      break;
    }
    case 'statsError':if(s){s.statsError=v.message;if(s===current)drawStats(s)}break;
    case 'listing':
      if(!s)return;
      if(s.path!==v.path){s.filter='';if(s===current)$('fileFilter').value=''}
      s.path=v.path;s.entries=v.entries;
      fileBusy(s,false,fileCounts(s));
      renderFiles(s);break;
    case 'cancel':if(s)fileBusy(s,false,tr('已取消'));break;
    case 'progress':if(s)fileBusy(s,true,(s.transfer==='upload'?tr('已上传 '):tr('已下载 '))+size(v.bytes));break;
    case 'transferred':
      if(!s)return;
      fileBusy(s,false,(s.transfer==='upload'?tr('上传完成 · '):tr('下载完成 · '))+size(v.bytes));
      toast(nameOf(s.profile)+' · '+s.status);
      if(s.transfer==='upload')list(s,s.path);break;
    case 'fileError':
      if(s){if(s===current)$('path').value=s.path||'.';fileBusy(s,false,v.message)}
      break;
    case 'error':
      if(v.action==='savePreferences'){
        $('savePrefs').disabled=false;
        text('prefStatus',tr('保存设置失败')+' · '+v.message);
        break;
      }
      if(['connect','reconnect'].includes(v.action)){waitForConnection(false);$('secret').focus()}
      if(s?.busy)fileBusy(s,false,v.message);
      toast(v.message);break;
    default:modelEvent(v);
  }
};
initPreferences();
choose('ssh');
post('init');
ai('settings');
