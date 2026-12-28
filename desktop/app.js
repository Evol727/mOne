"use strict";
// Application state, view selection and event dispatch.

let state, draft="", section="", matches=[], finding=0, busy=false, pollTimer;

function rail() {
 const nav=(id,name,caption=name)=>`<button data-act="${id}" aria-label="${esc(name)}" title="${esc(name)}">${icon(id==="home"?"projectGrid":id,21)}<span>${esc(caption)}</span></button>`;
 if($("#rail").lang!==document.documentElement.lang||!$("#rail").children.length){
  $("#rail").lang=document.documentElement.lang;
  $("#rail").innerHTML=nav("home",t("工作台","Studio"))+nav("folder",t("我的项目","Projects"),t("项目","Projects"))+
   nav("history",t("历史会话","Conversations"),t("会话","History"))+nav("teamManage",t("Agent 管理","Agent manager"),t("Agent 管理","Agents"));
  $("#bottom").innerHTML=nav("settings",t("设置","Settings"));
 }
 const d=state.task;
 const place=d?.demo?t("包邮规则演示","Shipping demo"):d?.label||t("工作台","Studio");
 $("#location").innerHTML=`<strong>mOne</strong><span>/</span><button data-act="folder" title="${esc(d?.root||"")}"><bdi class="ellipsis">${esc(place)}</bdi>${icon("down",14)}</button>`;
 $("#status").innerHTML=button("safety",state.online?t("联网前确认","Ask before sending"):t("已锁定离线","Offline only"),state.online?"shield":"lock","")+(d?button("new",t("项目列表","All projects"),"folder",""):button("boardPalette",t("快速切换","Switch")+"  Ctrl K","search",""));
 setActive();
}
function setActive(){
 const tab=({boardQueue:"home",boardSaves:"home",teamHub:"teamManage",teamAgents:"teamManage",models:"teamManage",guide:"settings",lab:"settings",compass:"settings"})[section]||section||"home";
 let current;
 document.querySelectorAll("nav button").forEach(b=>{
  const active=b.dataset.act===tab;
  b.classList.toggle("active",active);
  b.setAttribute("aria-pressed",String(active));
  if(active)current=b;
 });
 const mark=$("#navMark");
 mark.hidden=!current;
 if(current){
  const y=current.getBoundingClientRect().top-$("aside").getBoundingClientRect().top+$("aside").scrollTop;
  mark.style.transform="translateY("+y+"px)";
  mark.style.height=current.offsetHeight+"px";
 }
}
window.addEventListener("resize",setActive);
function render(){
 clearTimeout(pollTimer);
 beforeBoardRender();
 library=null;
 document.documentElement.lang=t("zh-CN","en");
 applyAppearance();
 syncAgentPicks();
 rail();
 if(state.race){renderRace();return}
 if(state.team){teamConsent();return}
 const d=state.task;
 if(!d){projectHome();return}
 if(["Consent","Apply","Discard"].includes(d.page)){review();return}
 if(!d.demo&&deskView==="board"){projectBoard();return}
 if(d.demo&&d.page==="Write"&&!d.chat.turns.length&&!d.patch){
  main.innerHTML=`<section class="hero"><h1>${t("包邮规则演示","Shipping demo")}</h1>
  ${composer(false)}${d.notice?`<div class="hint break">${esc(d.notice)}</div>`:""}
  <div class="actions">${button("send",t("开始演示","Start demo"),"check","secondary")}</div></section>`;
  bindComposer();return;
 }
 conversation();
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
 if (["theme","reduced","guided"].includes(action)) return appearanceAction(action,value,source);
 if(action==="go"){
  dialog.close();
  if(value===section)hide();
  await act(value,"",source);return;
 }
 if(action.startsWith("board")&&!state.race&&!state.team){await boardAction(action,value,source);return}
 if(action.startsWith("race")){await raceAction(action,value);return}
 if(state.race&&!["safety","hide","close","lock","lockNow","copyCode"].includes(action)){
   toast(t("请先完成或退出竞赛","Finish or exit the comparison first"));return;
 }
 if(["roomWrite","roomPause","roomPost","roomCancel"].includes(action)){await roomAction(action,value);return}
 if(d?.page==="Running"&&!d.demo&&action==="home"){showDesk("board");return}
 if(d?.page==="Running"&&!["stop","safety","lock","lockNow","hide","close","copyCode","copyReply"].includes(action)){
  toast(t("请等待任务完成，或先停止任务","Wait for completion or stop the task first"));return;
 }
 if(action.startsWith("team")){await teamAction(action,value);return}
 // Resolve feature actions only after the race and running-task gates.
 if (Object.hasOwn(modelActions, action)) return modelActions[action](value, source);
 if (Object.hasOwn(chatActions, action)) return chatActions[action](value, source);
 if (Object.hasOwn(panelViews, action)) return show(action);
 switch(action){
  case "guide":
   drawer("guide",t("快速开始","Quick start"),welcome(true));
   detectWelcome(true);return;
  case "tryTeam":await teamAction("teamDemo");return;
  case "home":if(d&&!d.demo){showDesk("board");return}hide();$("#prompt")?.focus({preventScroll:true});return;
  case "new":
   if(state.background)throw new Error(t("请先处理其他正在运行的副本","Other copies are still running"));
   clearDraft();deskView="board";
   await update("home");$("#prompt")?.focus();return;
  case "hide":hide();return;
  case "close":dialog.close();return;
  case "lock":modal(t("锁定离线？","Lock offline?"),`<p class="hint">${t("将停止正在运行的任务并禁用联网，重启后恢复。已发出的请求无法撤回。","Stops the current task and disables network access until restart. Sent requests cannot be recalled.")}</p>`,"lockNow",t("锁定离线","Lock offline"));return;
  case "lockNow":await update("lock");return;
  case "lang":await update("lang",{lang:value});return;
  case "browse":await openProject(await rpc("browse"));return;
  case "open":await openProject(value);return;
  case "pathOpen":{
   const text=$("#path").value.trim().replace(/^"|"$/g,"");
   if(/^[a-z]:[\\/]/i.test(text))await openProject(text);
   else if($("#projects .line"))await openProject($("#projects .line").dataset.value);
   else await openProject(await rpc("browse"));return;
  }
  case "favorite":{
   state=await rpc("favorite",{path:value});
   const pinned=state.projects.find(p=>p.path===value)?.favorite;
   if(!state.task)projectHome();
   const hint=pinned?t("取消收藏","Unpin"):t("收藏","Pin");
   source.setAttribute("aria-pressed",String(!!pinned));source.title=hint;source.setAttribute("aria-label",hint);return;
  }
  case "demo":clearDraft();await update("demo");return;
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
document.addEventListener("click",async e=>{
 const b=e.target.closest("[data-act]");
 if(!b||busy||b.disabled)return;
 const action=b.dataset.act;
 busy=true;
 const delay=setTimeout(()=>document.body.style.cursor="progress",300);
 try{await act(action,b.dataset.value,b)}
 catch(err){
  if(["approve","cancel"].includes(action)){
   dialog.close();state=await rpc("init");render();
  }
  fail(err);
 }finally{busy=false;clearTimeout(delay);document.body.style.cursor=""}
});
$("#shade").dataset.act="hide";
document.addEventListener("keydown",e=>{
 if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==="k"&&!e.isComposing){
  e.preventDefault();
  if(!busy&&!dialog.open&&state)commands();
  return;
 }
 if(e.key==="Escape"&&!dialog.open&&!busy){if(!panel.hidden)hide();else if(projectKey()&&deskView!=="board")showDesk("board")}
});
window.addEventListener("resize",()=>{if(dialog.open&&dialog.onscroll)dialog.onscroll()});
async function start(){
 installDrop();
 state=await rpc("init");
 render();
 if(state.initial)await openProject(state.initial);
}

start().catch(fail);
