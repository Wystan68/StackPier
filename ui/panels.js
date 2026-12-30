'use strict';

const panels={
  mounts:{
    columns:[['path','挂载点'],['device','文件系统'],['kind','类型'],['total','总容量'],['used','已用'],['free','可用'],['percent','使用率']],
    sort:'percent',order:-1,placeholder:'搜索挂载点或设备',hint:'容量与使用率来自 df，保留空间可能影响可用容量。'
  },
  docker:{
    columns:[['name','容器名称'],['state','状态'],['image','镜像'],['status','运行情况'],['ports','端口'],['id','容器 ID']],
    sort:'name',order:1,placeholder:'搜索容器、镜像或端口',hint:'显示当前 Docker 上下文的全部容器，包括已停止的容器。'
  },
  processes:{
    columns:[['pid','PID'],['name','进程名'],['user','用户'],['state','状态'],['cpu','CPU'],['mem','内存占比'],['rss','驻留内存'],['elapsed','已运行']],
    sort:'cpu',order:-1,placeholder:'搜索全部进程 · 名称、用户或 PID',hint:'CPU 为 ps 报告的进程生命周期平均值，多核进程可能超过 100%。'
  },
  network:{
    columns:[['name','网卡'],['rx','下行速率'],['tx','上行速率'],['received','累计接收'],['sent','累计发送']],
    sort:'rx',order:-1,placeholder:'搜索网卡',hint:'汇总所有非回环网卡。虚拟网卡与物理网卡可能记录同一流量。'
  }
};
const dockerStates=new Map(Object.entries({
  running:'运行中',exited:'已停止',restarting:'重启中',created:'已创建',paused:'已暂停',dead:'异常',removing:'移除中'
}));
const psStates=new Map(Object.entries({
  S:'休眠',R:'运行',D:'等待 I/O',Z:'僵尸',T:'停止',t:'跟踪',I:'空闲',X:'退出'
}));
let panel='summary',sortKey='',order=1,pollTimer;
const rate=value=>value==null?'—':size(value)+'/s';
const detailPanel=()=>['processes','mounts','docker'].includes(panel);

function processView(page=0){
  $('recordList').scrollTop=0;
  session(current,'processView',{query:{needle:$('recordFilter').value,sort:sortKey,ascending:order===1,page}});
}

function initPanels(){
  on('details',()=>openPanel('summary'));
  all('[data-panel]').forEach(b=>b.onclick=()=>openPanel(b.dataset.panel));
  all('[data-open-panel]').forEach(b=>b.onclick=()=>openPanel(b.dataset.openPanel));
  $('overview').addEventListener('close',()=>clearInterval(pollTimer));
  on('reloadPanel',requestPanel);
  on('prevPage',()=>processView(Math.max(0,current.inventory.processes.page-1)));
  on('nextPage',()=>processView(current.inventory.processes.page+1));
  $('recordFilter').oninput=$('virtual').onchange=()=>{
    $('recordList').scrollTop=0;
    if(panel==='processes')processView();
    else renderPanel();
  };
}
function openPanel(key){
  if(!current?.term)return;
  clearInterval(pollTimer);
  panel=key;
  current.inventory??={};
  const cfg=panels[key];
  sortKey=cfg?.sort;
  order=cfg?.order;
  $('recordFilter').value='';
  $('recordFilter').placeholder=tr(cfg?.placeholder||'');
  $('recordList').scrollTop=$('recordList').scrollLeft=0;
  for(const button of all('[data-panel]')){
    const active=button.dataset.panel===key;
    button.classList.toggle('selected',active);
    button.setAttribute('aria-pressed',String(active));
  }
  $('largeCharts').hidden=key!=='summary';
  $('records').hidden=!cfg;
  $('resources').hidden=!['cpu','memory'].includes(key);
  $('resourceChart').scrollTop=0;
  if(key==='processes')processView();
  $('showVirtual').hidden=key!=='mounts';
  $('reloadPanel').hidden=!detailPanel();
  $('netTrends').hidden=key!=='network';
  if(!$('overview').open)$('overview').showModal();
  renderPanel();
  if(detailPanel()){
    requestPanel();
    pollTimer=setInterval(requestPanel,key==='processes'?5000:10000);
  }
}
function requestPanel(){
  if(!$('overview').open||!current?.term||!detailPanel())return;
  const state=current.inventory[panel]??={};
  if(state.pending)return;
  state.pending=true;
  session(current,'inspect',{panel});
  $('reloadPanel').disabled=true;
  text('panelTime',tr('读取中…'));
}
function inventoryReply(s,v){
  if(!s.inventory || !panels[v.panel])return;
  if(v.cached)Object.assign(s.inventory[v.panel]??={},v.data);
  else s.inventory[v.panel]={...v.data,error:v.error,at:new Date().toLocaleTimeString()};
  if(s===current && panel===v.panel && $('overview').open)renderPanel();
}
function renderTrends(s){
  const node=$('netTrends');
  node.replaceChildren();
  const last=s.statsError?null:s.history.at(-1);
  for(const [key,title,color] of [['rx',tr('↓ 下行'),'#316fe9'],['tx',tr('↑ 上行'),'#df8832']]){
    const card=el('div');
    const titleNode=el('span','',title);
    titleNode.style.color=color;
    card.append(titleNode,el('b','',rate(last?.[key])));
    const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
    svg.setAttribute('viewBox','0 0 200 52');
    svg.setAttribute('preserveAspectRatio','none');
    svg.innerHTML=graph(s.history,key,color,Math.max(1,...s.history.map(d=>d[key]||0)));
    card.append(svg);
    node.append(card);
  }
}
function cell(td,key,row){
  const value=row[key];
  if(key==='state'){
    const isDocker=panel==='docker';
    const label=isDocker?dockerStates.get(value):psStates.get(value[0]);
    const tag=el('span','stateTag',tr(label)||value);
    if(['running','R'].includes(isDocker?value:value[0]))tag.classList.add('healthy');
    if(['dead','restarting','Z','D'].includes(isDocker?value:value[0]))tag.classList.add('warning');
    tag.title=value;
    td.append(tag);
  }else if(key==='percent'){
    const fill=el('i');
    fill.style.width=Math.min(100,value)+'%';
    const meter=el('span','usageBar'+(value>=90?' hot':value>=75?' warm':''));
    meter.append(fill);
    td.append(meter,document.createTextNode(value+'%'));
  }else if(['total','used','rss','free'].includes(key)){
    td.textContent=(value<0?'−':'')+size(Math.abs(value)*1024);
  }else if(key==='cpu'||key==='mem'){
    td.textContent=value.toFixed(1)+'%';
  }else if(key==='tx'||key==='rx'){
    td.className=key==='tx'?'up':'down';
    td.textContent=rate(value);
  }else if(key==='sent'||key==='received'){
    td.textContent=size(value);
  }else{
    td.textContent=value||'—';
    td.title=td.textContent;
  }
}
function renderPanel(){
  const s=current;
  if(!s?.term)return;
  const last=s.history.at(-1);
  text('panelTime',last?tr('更新于 ')+last.at:'');
  if(panel==='summary'){
    text('panelHint',s.uptimeText);
    return;
  }
  if(panel==='cpu'||panel==='memory')return renderResources(s);
  const live=panel==='network';
  const processes=panel==='processes';
  const cfg=panels[panel];
  const state=live?{rows:last?.interfaces,error:s.statsError}:s.inventory?.[panel]||{};
  if(live)renderTrends(s);
  $('reloadPanel').disabled=!!state.pending;
  if(!live)text('panelTime',state.pending?tr('读取中…'):(state.at?tr('更新于 ')+state.at+' · ':'')+(panel==='processes'?tr('5 秒刷新'):tr('10 秒刷新')));
  text('panelHint',state.partial?(processes?tr('部分进程记录格式异常，已跳过。'):tr('仅显示部分数据，最多 2,000 行。')):tr(cfg.hint));
  const needle=$('recordFilter').value.trim().toLowerCase();
  let source=state.rows||[];
  if(panel==='mounts'&&!$('virtual').checked){
    source=source.filter(r=>r.path==='/'||!['tmpfs','devtmpfs','ramfs'].includes(r.kind));
  }
  const rows=processes?source:source.filter(r=>!needle||Object.values(r).some(v=>String(v).toLowerCase().includes(needle)));
  const count=needle?rows.length+' / '+source.length:source.length;
  const summary={
    mounts:count+tr(' 个挂载点'),
    docker:count+tr(' 个容器 · ')+rows.filter(r=>r.state==='running').length+tr(' 个运行中'),
    processes:(state.filtered?tr('匹配 ')+state.matches:tr('前 ')+rows.length)+tr(' / 共 ')+state.total+tr(' 个进程'),
    network:count+tr(' 张网卡')
  };
  text('recordCount',state.error?tr('暂不可用'):!state.rows?tr('正在采集…'):summary[panel]);
  $('pages').hidden=!processes||!(state.pages>1);
  if(!$('pages').hidden){
    text('pageNumber',(state.page+1)+' / '+state.pages);
    $('prevPage').disabled=state.page===0;
    $('nextPage').disabled=state.page>=state.pages-1;
  }
  const table=$('recordTable');
  table.className=panel;
  const before=$('recordList').scrollTop;
  const header=el('tr');
  for(const [key,label] of cfg.columns){
    const th=el('th');
    const b=el('button','',tr(label)+(key===sortKey?(order===1?' ↑':' ↓'):''));
    if(key===sortKey)th.setAttribute('aria-sort',order===1?'ascending':'descending');
    b.onclick=()=>{
      order=sortKey===key?-order:typeof rows[0]?.[key]==='number'?-1:1;
      sortKey=key;
      $('recordList').scrollTop=0;
      if(processes)processView();
      else renderPanel();
    };
    th.append(b);header.append(th);
  }
  table.tHead.replaceChildren(header);
  if(!processes)rows.sort((a,b)=>{
    const x=a[sortKey],y=b[sortKey];
    if(x==null||y==null)return Number(x==null)-Number(y==null);
    return order*(typeof x==='number'?x-y:x.localeCompare(y,prefs.language,{numeric:true}));
  });
  const fragment=document.createDocumentFragment();
  if(!state.error)for(const row of rows){
    const rowNode=el('tr');
    for(const [key] of cfg.columns)cell(rowNode.insertCell(),key,row);
    fragment.append(rowNode);
  }
  table.tBodies[0].replaceChildren(fragment);
  const empty=$('recordEmpty');
  empty.hidden=!state.error&&!!rows.length;
  empty.textContent=state.error||(!state.rows?tr('正在读取服务器数据…'):needle?tr('无匹配记录'):
    panel==='docker'?tr('当前没有容器'):panel==='mounts'?tr('没有可见挂载点，请尝试显示临时文件系统'):tr('暂无记录'));
  $('recordList').scrollTop=before;
}

const percent=value=>value==null?'—':value.toFixed(1)+'%';
function renderResources(s){
  const history=s.history,last=history.at(-1);
  const facts=$('resourceFacts'),box=$('resourceChart'),scroll=box.scrollTop;
  facts.replaceChildren();
  box.replaceChildren();
  const cpu=panel==='cpu';
  box.className=cpu?'coreGrid':'memoryChart';
  const cores=Object.entries(last?.cores||{});
  if(!last||s.statsError||(cpu&&!cores.length)){
    text('panelHint','');
    box.append(el('div','resourceEmpty',s.statsError||(!last?tr('正在等待首次采样…'):tr('未收到逐核数据，请检查 /proc/stat'))));
    return;
  }
  const fact=(title,value)=>{
    const card=el('div');
    card.append(el('span','',title),el('strong','',value));
    facts.append(card);
  };
  const values=history.map(d=>cpu?d.cpu:d.mem).filter(v=>v!=null);
  const peak=values.length?percent(Math.max(...values)):'—';
  const range=history.length>1?history[0].at+' – '+last.at:tr('等待下一次采样');
  if(cpu){
    fact(tr('CPU 总使用率'),percent(last.cpu));
    fact(tr('逻辑核心'),cores.length);
    fact(tr('平均使用率'),values.length?percent(values.reduce((a,b)=>a+b,0)/values.length):'—');
    fact(tr('峰值使用率'),peak);
    box.style.setProperty('--columns',Math.min(4,cores.length));
    const grid=document.createDocumentFragment();
    for(const [id,value] of cores){
      const card=el('div','coreCard');
      const color=value>=90?'#d05642':value>=75?'#d38923':'#316fe9';
      const amount=el('b','',percent(value));
      amount.style.color=color;
      card.append(el('span','','CPU '+id),amount);
      const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
      svg.setAttribute('viewBox','0 0 200 52');
      svg.setAttribute('preserveAspectRatio','none');
      const points=history.map(d=>({value:d.cores?.[id]}));
      // An offline core starts a fresh line when it comes back.
      const gap=points.findLastIndex(d=>d.value==null);
      svg.innerHTML=graph(points.slice(gap+1),'value',color,100);
      card.append(svg);
      grid.append(card);
    }
    box.append(grid);
    box.scrollTop=scroll;
    text('panelHint',last.cpu==null?tr('正在采集，第二次采样后显示使用率'):tr('每个逻辑核心的使用率 · 纵轴 0–100% · ')+range);
  }else{
    fact(tr('内存使用率'),percent(last.mem));
    fact(tr('已用内存'),size(last.memUsed*1024));
    fact(tr('可用内存'),size((last.memTotal-last.memUsed)*1024));
    fact(tr('总内存'),size(last.memTotal*1024));
    drawMemory(box,history,values);
    text('panelHint',tr('已用内存按总内存减可用内存计算 · 峰值 ')+peak);
  }
}
function drawMemory(box,history,values){
  const low=Math.min(...values),high=Math.max(...values);
  const step=Math.ceil((high-low+2)/4);
  const min=Math.max(0,Math.min(100-4*step,Math.floor((low+high)/2)-2*step));
  const max=Math.min(100,min+step*4);
  const title=el('div','memoryTitle');
  const readout=el('span');
  const describe=i=>{
    const sample=history[i];
    readout.textContent=sample.at+'   '+size(sample.memUsed*1024)+'  ·  '+percent(sample.mem);
  };
  describe(history.length-1);
  title.append(el('strong','',tr('内存使用趋势')),readout);
  const plot=el('div','memoryPlot');
  for(let i=0;i<=4;i++){
    const line=el('div','gridLine');
    line.style.top=i*25+'%';
    line.append(el('span','',(max-i*(max-min)/4)+'%'));
    plot.append(line);
  }
  const svg=document.createElementNS('http://www.w3.org/2000/svg','svg');
  svg.setAttribute('viewBox','0 0 800 240');
  svg.setAttribute('preserveAspectRatio','none');
  const points=values.map((v,i)=>[values.length===1?800:i*800/(values.length-1),240*(max-v)/(max-min)]);
  const coords=points.map(p=>p.join(',')).join(' ');
  svg.innerHTML='<defs><linearGradient id="memFill" x2="0" y2="1"><stop stop-color="#8458dd" stop-opacity=".21"/><stop offset="1" stop-color="#8458dd" stop-opacity=".025"/></linearGradient></defs>'+
    '<polygon points="'+points[0][0]+',240 '+coords+' 800,240" fill="url(#memFill)"/>'+
    '<polyline points="'+coords+'" fill="none" stroke="#8254d9" stroke-linejoin="round" stroke-width="2" vector-effect="non-scaling-stroke"/>';
  const cursor=el('i','sampleCursor');
  const select=i=>{
    cursor.style.left=points[i][0]/8+'%';
    cursor.style.top=points[i][1]/2.4+'%';
    describe(i);
  };
  select(history.length-1);
  plot.onpointermove=e=>{
    const bounds=plot.getBoundingClientRect();
    const x=Math.max(0,Math.min(1,(e.clientX-bounds.left)/bounds.width));
    select(Math.round(x*(history.length-1)));
  };
  plot.onpointerleave=()=>select(history.length-1);
  plot.append(svg,cursor);
  const axis=el('div','timeAxis');
  const n=Math.min(history.length,5);
  for(let i=0;i<n;i++){
    const at=n===1?0:Math.round(i*(history.length-1)/(n-1));
    const label=el('span','',history[at].at);
    label.style.left=points[at][0]/8+'%';
    axis.append(label);
  }
  box.append(title,plot,axis);
}
