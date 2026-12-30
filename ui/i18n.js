'use strict';
const translations=/*EN*/;
const defaults={language:'zh-CN',fontSize:13,terminalSize:13};
let prefs={...defaults};
const english=()=>prefs.language==='en';
function tr(key){
  return english()&&Object.hasOwn(translations,key)?translations[key]:key;
}
// Only localize structured application errors. Terminal data, filenames and chat content stay untouched.
function errorLabel(message){
  if(!english()||typeof message!=='string')return message;
  if(Object.hasOwn(translations,message))return tr(message);
  if(message.startsWith('服务器指纹已变化，连接被阻止。已记录 ')){
    return message.replace('服务器指纹已变化，连接被阻止。已记录 ',tr('服务器指纹已变化，连接被阻止。已记录 ')).replace('，当前 ',tr('，当前 '));
  }
  for(const prefix of ['对话仅保留在内存：','连接配置读取失败，未覆盖原文件。','无法读取 AI 配置，保留原文件。']){
    if(message.startsWith(prefix))return tr(prefix)+message.slice(prefix.length);
  }
  return message.split(': ').map(part=>part.replace(/^(HTTP [0-9]+，)?(.+)$/,(_,status,reason)=>(status?status.replace('，',' · '):'')+tr(reason))).join(': ');
}
const staticLabels=[];
function initPreferences(){
  // Capture only application templates, before any session data is displayed.
  const walker=document.createTreeWalker(document.body,NodeFilter.SHOW_TEXT);
  for(let node=walker.nextNode();node;node=walker.nextNode()){
    const key=node.data.trim();
    if(!Object.hasOwn(translations,key))continue;
    const original=node.data;
    staticLabels.push(()=>{node.data=original.replace(key,()=>tr(key))});
  }
  for(const node of all('[title],[placeholder],[aria-label]')){
    for(const attr of ['title','placeholder','aria-label']){
      const key=node.getAttribute(attr);
      if(key && Object.hasOwn(translations,key))staticLabels.push(()=>node.setAttribute(attr,tr(key)));
    }
  }
  for(const [id,min,max] of [['fontSize',11,17],['terminalSize',10,26]]){
    for(let i=min;i<=max;i++)$(id).add(new Option(i+' px',i));
    $(id).onchange=previewSizes;
  }
  on('defaultSize',()=>setSizes(defaults));
  $('preferences').onsubmit=e=>{
    e.preventDefault();
    $('savePrefs').disabled=true;
    text('prefStatus',tr('正在保存设置…'));
    post('savePreferences',{preferences:{language:$('language').value,
      fontSize:Number($('fontSize').value),terminalSize:Number($('terminalSize').value)}});
  };
}
function fileCounts(s){
  const folders=s.entries.filter(f=>f.dir).length;
  const files=s.entries.length-folders;
  return english()?folders+' folder'+(folders===1?'':'s')+', '+files+' file'+(files===1?'':'s'):
    folders+' 个目录，'+files+' 个文件';
}
function previewSizes(){
  $('settings').style.setProperty('--preview',Number($('fontSize').value)+'px');
  $('settings').style.setProperty('--preview-terminal',Number($('terminalSize').value)+'px');
}
function setSizes(values){
  $('fontSize').value=values.fontSize;
  $('terminalSize').value=values.terminalSize;
  previewSizes();
}
function openSettings(){
  $('language').value=prefs.language;
  setSizes(prefs);
  $('savePrefs').disabled=false;
  text('prefStatus','');
  $('settings').showModal();
}
function applyPreferences(next,saved){
  const changed=next.language!==prefs.language;
  prefs=next;
  const root=document.documentElement;
  root.lang=next.language;
  root.style.setProperty('--font-scale',next.fontSize/13);
  root.style.setProperty('--ui-size',next.fontSize+'px');
  if(changed){
    for(const localize of staticLabels)localize();
    authLabels(useKey);
    featureLabels(protocol==='ssh');
    text('title',tr(selected>=0?'连接服务器':'新建连接'));
    $('status').lastElementChild.textContent=tr($('fields').disabled?'连接中…':'未连接');
    renderNav();
    describeModel();
    if(ids.length)targetLabels();
    if(chat)showChat(chat);
    if(saved)ai('settings');
  }
  for(const s of sessions.values()){
    if(s.term)s.term.options.fontSize=next.terminalSize;
    if(changed && !s.busy && s.path)s.status=fileCounts(s);
  }
  if(current){
    text('fileTitle',tr(current.term?'远程文件 · SFTP':'远程文件 · FTP'));
    renderFiles(current);
    if(current.term)drawStats(current);
  }
  if(saved){
    $('settings').close();
    toast(tr('已保存设置'));
  }
  requestAnimationFrame(resizeTerm);
}
