"use strict";
// Application state, view selection and event dispatch.

let state, draft="", section="", matches=[], finding=0, busy=false, pollTimer;

function rail() {
 const nav=(id,name)=>`<button data-act="${id}" aria-label="${esc(name)}" title="${esc(name)}">${icon(id==="home"?"projectGrid":id,17)}<span>${esc(name)}</span></button>`;
 const bar=$("#rail");
 if(bar.lang!==document.documentElement.lang||!bar.children.length){
  bar.lang=document.documentElement.lang;
  bar.innerHTML=nav("home",t("工作台","Studio"))+nav("folder",t("项目","Projects"))+
   nav("history",t("会话","History"))+nav("teamManage",t("Agent 管理","Agents"))+nav("tasks",t("任务","Tasks"))+'<i id="navLine" aria-hidden="true"></i>';
  bar.querySelector("[data-act=tasks]").insertAdjacentHTML("beforeend",'<span class="task-summary" aria-hidden="true"></span>');
  bar.setAttribute("aria-label",t("主导航","Navigation"));
  $("#bottom").setAttribute("aria-label",t("偏好设置","Preferences"));
  $("#bottom").innerHTML=nav("settings",t("设置","Settings"));
  $("#status").innerHTML=`<button data-act="switcher" aria-keyshortcuts="Control+k" title="${t("快速切换","Switch")}">${icon("search",16)}<span>${t("快速切换","Switch")}</span><kbd>Ctrl K</kbd></button>`;
 }
 if(!$("#status [data-act=safety]")||$("#status").dataset.online!==String(state.online)){
  const title=state.online?t("联网前确认","Ask before sending"):t("已锁定离线","Offline only");
  $("#status [data-act=safety]")?.remove();
  $("#status").insertAdjacentHTML("beforeend",`<button data-act="safety" aria-label="${title}" title="${title}">${icon(state.online?"shield":"lock",16)}<span>${title}</span></button>`);
  $("#status").dataset.online=state.online;
 }
 setActive();refreshTasks();
}
function alignNavLine(){
 const bar=$("#rail"),line=$("#navLine"),active=bar.querySelector(".active");
 if(!line)return;
 line.hidden=!active;
 if(active)line.style.transform=`translateX(${active.offsetLeft+12}px) scaleX(${(active.offsetWidth-24)/64})`;
}
new ResizeObserver(alignNavLine).observe($("#rail"));
function setActive(){
 const tab=pageTab(section);
 document.querySelectorAll("nav button").forEach(b=>{
  const active=b.dataset.act===tab;
  b.classList.toggle("active",active);
  if(active)b.setAttribute("aria-current","page");else b.removeAttribute("aria-current");
 });
 alignNavLine();
}
function render(){
 clearTimeout(pollTimer);
 beforeBoardRender();
 if(panel.hidden)library=null;
 document.documentElement.lang=t("zh-CN","en");
 applyAppearance();
 syncAgentPicks();
 rail();
 if(state.race){renderRace();return}
 if(state.team){teamConsent();return}
 const d=state.task;
 if(!d){projectHome();return}
 if(["Consent","Apply","Discard"].includes(d.page)){review();return}
 projectBoard();
}
let findTimer;
function suggest(){
 const n=++finding;
 clearTimeout(findTimer);matches=[];
 if(state.task||!$("#hits"))return;
 const hits=$("#hits"),label=$("#projectLabel"),placeholder=t("选择项目","Choose project");
 if(!draft.trim()){hits.replaceChildren();label.textContent=placeholder;return}
 findTimer=setTimeout(async()=>{
  try{
   const result=await rpc("find",{text:draft});
   if(n!==finding||state.task||!$("#hits"))return;
   matches=result;
   label.textContent=result[0]?.best?result[0].label:placeholder;
   if(!hits.firstChild)hits.innerHTML='<div class="hits"></div>';
   hits.firstChild.innerHTML=`<div class="cap">${t("本机项目","Local projects")}</div>${result.slice(0,3).map(p=>line("open",p.label,p.path,"folder",p.best,p.path)).join("")||line("browse",t("打开项目文件夹","Open a folder"),t("未找到匹配的项目","No match found"),"folder")}`;
  }catch(err){if(n===finding){hits.replaceChildren();label.textContent=placeholder;fail(err)}}
 },150);
}

function review(){
 const d=state.task, consent=d.page==="Consent", apply=d.page==="Apply";
 const title=consent?t("允许本次联网？","Allow this turn online?"):apply?t("写回原项目？","Apply to the original project?"):t("恢复到本轮之前？","Restore the previous save?");
 const action=consent?t("允许本次并开始","Allow this turn"):apply?t("确认写回","Apply changes"):t("从存档恢复","Restore");
 const scope=state.mode==="opencode"?t("内置 OpenCode 在 mOne 沙箱外运行，只启用副本内的文件读写和搜索工具。代码和工具输出可能发给下方服务，按服务商规则计费。","Bundled OpenCode runs outside mOne’s sandbox with file and search tools enabled in the copy. The provider may receive code and tool output. Provider fees may apply."):d.endpoint?t("本机 Codex 在 mOne 沙箱外管理文件与工具。代码和命令输出可能发给下方服务，费用由服务商收取。","Local Codex manages files and tools outside mOne’s sandbox. The provider may receive code and command output. Provider fees apply."):
 state.mode==="isolated"?t("隔离模式会向 OpenAI 发送代码和命令输出。使用 FON_OPENAI_API_KEY，API 单独计费。","The sandbox can send code and tool output to OpenAI using FON_OPENAI_API_KEY. API charges apply."):
 t("本机 Codex 在 mOne 沙箱外管理文件与工具。代码和命令输出可能发给 OpenAI，使用 ChatGPT 账号额度。","Local Codex controls files and tools outside mOne’s sandbox. Code and tool output may go to OpenAI using your ChatGPT allowance.");
 let body=`<dl><dt>${t("项目","Project")}</dt><dd>${esc(d.root)}</dd><dt>${t("副本","Copy")}</dt><dd>${esc(d.copy)}</dd>`;
 if(consent){
  body+=`<dt>${t("模型","Model")}</dt><dd>${esc(d.agent)}</dd><dt>${state.mode==="opencode"?"OpenCode":"Codex"}</dt><dd>${esc(d.cli)}</dd>`;
  if(d.endpoint)body+=`<dt>${t("协议","Format")}</dt><dd>${esc(d.wire)}</dd><dt>API</dt><dd>${esc(d.endpoint)}</dd>`;
  body+=`</dl><p class="hint warn">${esc(scope)}</p><strong>${t("本轮发送内容","Request")}</strong><pre>${esc(d.request)}</pre>`;
 }else{
  body+=`</dl><div class="hint warn">${apply?t("写回包含此前改动的完整差异，不自动提交。","Applies the full diff, including earlier edits, without committing."):t("在新副本中恢复文件，保留当前副本。","Restores files in a new copy and keeps the current copy.")}${apply&&!d.passed?t(" 尚无通过项目测试的记录。"," No passing project test on record."):""}</div>`;
  if(apply&&d.review)body+=`<p class="hint warn">${esc(d.review)} · ${esc(d.finding)}</p>`;
  if(apply)body+=diff(d.patch);
 }
 modal(title,body,"approve",action,"cancel");
 reviewGate("approve",action);
}

async function update(cmd,fields={}){
 const data=await rpc(cmd,fields);
 state=data;
 syncAgentPicks(cmd,fields);
 if(dialog.open)dialog.close();
 hide();render();
}
async function openProject(path){
 if(!path)return;
 const resumeTeam=section==="folder"&&panel.dataset.fromAgents;
 if(section==="folder"&&path===state.task?.root&&!resumeTeam){hide();return}
 const nameOnly=matches.some(h=>h.path===path&&h.nameOnly);
 const changed=state.task&&state.task.root!==path;
 deskView="board";
 await update("open",{path});
 if(changed)clearDraft();else if(nameOnly)draft="";
 if(changed||nameOnly)render();
 if(resumeTeam)void teamHub(resumeTeam);
}
async function act(action,value,source){
 const d=state.task;
 if (["theme","reduced","guided","notifications"].includes(action)) return appearanceAction(action,value,source);
 if(action==="go"){
  dialog.close();
  if(value===section)return;
  if(value.startsWith("board"))hide();
  await act(value,"",source);return;
 }
 if(action==="home"&&!panel.hidden){hide();return}
 if(action.startsWith("board")&&!state.race&&!state.team){await boardAction(action,value,source);return}
 if(action.startsWith("race")){await raceAction(action,value);return}
 if(state.race&&!["safety","hide","close","lock","lockNow","copyCode"].includes(action)){
   toast(t("请先完成或退出竞赛","Finish or exit the comparison first"));return;
 }
 if(action.startsWith("task"))return taskAction(action,value);
 if(["roomWrite","roomPause","roomPost","roomCancel"].includes(action)){await roomAction(action,value);return}
 if(d?.page==="Running"&&action==="home"){hide();return}
 if(d?.page==="Running"){
  if(action==="selectChat")return readConversation(Number(value));
  if(action==="open"&&value===d.root){hide();return}
  const browsing=["folder","history","teamManage","teamTab","teamRefresh","teamConnections","teamToggle","teamAgents","settings","pageBack","models","compass","guide"];
  if(!browsing.includes(action)&&!["stop","safety","lock","lockNow","hide","close","copyCode","copyReply"].includes(action)){
   toast(t("当前副本正在运行。切到空闲副本或等待任务结束。","Switch to an idle copy or wait for this task."));return;
  }
 }
 if(action.startsWith("team")){await teamAction(action,value);return}
 // Resolve feature actions only after the race and running-task gates.
 if (Object.hasOwn(modelActions, action)) return modelActions[action](value, source);
 if (Object.hasOwn(chatActions, action)) return chatActions[action](value, source);
 if (Object.hasOwn(panelViews, action)) return show(action);
 switch(action){
  case "guide":
   openPage("guide",t("快速开始","Quick start"),welcome(true));
   detectWelcome(true);return;
  case "home":if(!d)$("#prompt")?.focus({preventScroll:true});return;
  case "pageBack":return pageBack();
  case "new":
   if(state.background)throw new Error(t("请先处理其他正在运行的副本","Other copies are still running"));
   clearDraft();deskView="board";
   await update("home");$("#prompt")?.focus();return;
  case "hide":hide();return;
  case "close":dialog.close();return;
  case "lock":modal(t("锁定离线？","Lock offline?"),`<p class="hint">${t("将停止正在运行的任务并禁用联网，重启后恢复。已发出的请求无法撤回。","Stops the current task and disables network access until restart. Sent requests cannot be recalled.")}</p>`,"lockNow",t("锁定离线","Lock offline"));return;
  case "lockNow":await update("lock");return;
  case "lang":
   if(value===state.lang)return;
   state=await rpc("lang",{lang:value});
   rememberPage();render();settingsPanel();
   $(".languages [aria-pressed=true]")?.focus({preventScroll:true});return;
  case "browse":await openProject(await rpc("browse"));return;
  case "open":await openProject(value);return;
  case "pathOpen":{
   const text=$("#path").value.trim().replace(/^"|"$/g,"");
   if(/^[a-z]:[\\/]/i.test(text))await openProject(text);
   else if($("#projects .index-link"))await openProject($("#projects .index-link").dataset.value);
   else await openProject(await rpc("browse"));return;
  }
  case "favorite":{
   state=await rpc("favorite",{path:value});
   const pinned=state.projects.find(p=>p.path===value)?.favorite;
   if(!state.task)projectHome();
   if(section==="folder"){refreshProjectRow(value);return}
   const hint=pinned?t("取消收藏","Unpin"):t("收藏","Pin");
   source.setAttribute("aria-pressed",String(!!pinned));source.title=hint;source.setAttribute("aria-label",hint);return;
  }
  case "send":await send();return;
  case "approve":case "cancel":{
   const clear=action==="approve"&&["Consent","Discard"].includes(d?.page);
   await update(action,{revision:state.revision});
   if(clear){clearDraft();if(state.task?.page==="Write")render()}
   return;
  }
  case "apply":case "restore":case "refine":case "stop":await update(action,{revision:state.revision});return;
 }
}
// Keyboard navigation is immediate, including when a worker replies asynchronously.
document.addEventListener("keydown",()=>document.documentElement.setAttribute("data-keys",""),true);
document.addEventListener("pointerdown",()=>document.documentElement.removeAttribute("data-keys"),true);
document.addEventListener("click",async e=>{
 const b=e.target.closest("[data-act]");
 if(!b||busy||b.disabled)return;
 const action=b.dataset.act;
 if(action==="toggleRail"){
  const pane=$(".current-work"),start=pane.getBoundingClientRect().left;
  b.setAttribute("aria-pressed",document.documentElement.toggleAttribute("data-compact"));
  moveIntoPlace(pane,(start-pane.getBoundingClientRect().left)/6,0,.9);
  return;
 }
 if(action==="switcher"){commands();return}
 busy=true;
 const delay=setTimeout(()=>document.body.style.cursor="progress",300);
 try{
  if(taskTick)await taskTick;
  if(b.isConnected&&!b.disabled)await act(action,b.dataset.value,b);
 }
 catch(err){
  if(["approve","cancel"].includes(action)){
   dialog.close();state=await rpc("init");render();
  }
  fail(err);
 }finally{busy=false;clearTimeout(delay);document.body.style.cursor=""}
});
document.addEventListener("keydown",e=>{
 if(!e.isComposing&&(e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==="f"&&!dialog.open&&panel.querySelector(".index-search input")){
  e.preventDefault();const search=panel.querySelector(".index-search input");search.focus();search.select();return;
 }
 if(!e.isComposing&&!e.altKey&&!e.ctrlKey&&!e.metaKey&&e.target.matches?.("#rail button")&&["Home","End","ArrowLeft","ArrowRight"].includes(e.key)){
  const tabs=[...$("#rail").querySelectorAll("button")],i=tabs.indexOf(e.target);
  const n=e.key==="Home"?0:e.key==="End"?tabs.length-1:(i+(e.key==="ArrowRight"?1:-1)+tabs.length)%tabs.length;
  e.preventDefault();
  if(!busy){tabs[n].click();tabs[n].focus({preventScroll:true})}
  return;
 }
 if(!e.isComposing&&!e.altKey&&!e.ctrlKey&&!e.metaKey&&e.target.matches?.(":is(.agent-tabs,#themes,.compare-tabs,.index-filter,.languages,.task-filters) button")&&["ArrowLeft","ArrowRight"].includes(e.key)){
  const tabs=[...e.target.parentElement.querySelectorAll("button")];
  const next=tabs[(tabs.indexOf(e.target)+(e.key==="ArrowRight"?1:-1)+tabs.length)%tabs.length];
  e.preventDefault();
  if(!busy){next.focus();next.click()}
  return;
 }
 if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==="k"&&!e.isComposing){
  e.preventDefault();
  if(!busy&&!dialog.open&&state)commands();
  return;
 }
 if(e.key==="Escape"&&!dialog.open&&!busy){if(!panel.hidden){
   const back=panel.querySelector("[data-act=pageBack]");
   if(back)back.click();else hide();
  }else if(projectKey()&&deskView!=="board")showDesk("board")}
});
window.addEventListener("mone-tasks",()=>{
 if(state&&!busy&&!dialog.open&&!state.race&&!state.team){
  taskScope="all";
  if(section==="tasks")refreshTasks();else $("#rail [data-act=tasks]")?.click();
 }
});
window.addEventListener("resize",()=>{if(dialog.open&&dialog.onscroll)dialog.onscroll()});
async function start(){
 installDrop();
 state=await rpc("init");
 render();
 if(state.initial)await openProject(state.initial);
}

start().catch(fail);
