"use strict";

// The selected copy, rather than a conversation, owns the working view.
let deskView="board",inventory=null,pulseTimer,projectPath="",comparison=null;
const copyDrafts=new Map();
const copyTitle=name=>t("副本 ","Copy ")+name;
const copyRef=item=>({name:item.name,copyId:item.id});
const onBoard=()=>projectKey()&&deskView==="board"&&!state.race&&!state.team;
const boardRpc=(cmd,fields={})=>rpc(cmd,{revision:state.revision,...fields});
const boardItem=()=>inventory?.copies.find(c=>c.id===state.task?.copyId);
const taskLive=()=>state.task?.page==="Running";
const activityLabel=()=>taskLive()?t("执行详情","Live details"):t("任务与会话","Activity");
const cleanStatus=()=>t("无改动","Unchanged");
function beforeBoardRender(){
 clearTimeout(pulseTimer);
 const root=projectKey();
 if(root!==projectPath){
  projectPath=root;copyDrafts.clear();inventory=null;deskView="board";comparison=null;
 }
 if(state.background)schedulePulse();
}
function showDesk(view){
 hide();if(dialog.open)dialog.close();
 deskView=view;render();
}
function projectHome(){
 clearTimeout(findTimer);
 const rows=state.projects.slice().sort((a,b)=>Number(b.favorite)-Number(a.favorite));
 const cards=rows.slice(0,12).map(p=>`<div class="project-tile">
  <button data-act="open" data-value="${esc(p.path)}" title="${esc(p.path)}">
   <span class="folder-icon">${icon("project",23)}</span>
   <strong class="ellipsis">${esc(p.label)}</strong>
   <span class="ellipsis project-path">${esc(p.path)}</span>
   <span class="last-copy">${icon("branch",15)}${p.copy?esc(copyTitle(p.copy)):t("打开项目","Open project")}${icon("right",13)}</span>
  </button>
  ${square("favorite","star",p.favorite?t("取消收藏","Unpin"):t("收藏项目","Pin project"),`data-value="${esc(p.path)}" aria-pressed="${p.favorite}"`)}
 </div>`).join("");
 main.innerHTML=`<section class="projects-home">
 <div class="between page-title"><h1>${t("我的项目","My projects")}</h1>${button("browse",t("打开项目","Open folder"),"folder","primary")}</div>
 <div class="project-search">${icon("search",20)}
 <input id="prompt" type="text" maxlength="8000" autocomplete="off" spellcheck="false" aria-label="${t("查找项目","Find a project")}" placeholder="${t("搜索项目、粘贴路径或输入任务…","Search projects, paste a path or describe a task…")}">
 <span class="ellipsis" id="projectLabel"></span>${square("boardFind","next",t("打开","Open"))}</div>
 <div id="hits"></div>
 <div class="home-rows">
 ${cards?`<div class="between section-label"><h2>${t("最近打开","Recently opened")}</h2><div class="row">${button("boardSample",t("体验示例项目","Explore sample"),"preview","micro")}${button("folder",t("全部项目","All projects"),"right","micro")}</div></div>
 <div class="project-grid">${cards}</div>`:`<button class="sample-tile" data-act="boardSample">
  <span class="sample-art"><i></i><i></i></span>
  <span class="sample-info"><small>${t("示例项目","Sample project")}</small>
  <strong>${t("山野手记","Field Notes")}</strong><span>${t("2 个副本 · 3 个存档","2 copies · 3 saves")}</span></span>
  <span class="sample-open">${t("查看两版首页","Explore two designs")}${icon("right",16)}</span></button>`}
 ${!cards&&!state.prefs?.guided?welcome():""}
 </div></section>`;
 const input=$("#prompt");input.value=draft;
 input.oninput=()=>{draft=input.value;suggest()};
 input.onkeydown=e=>{if(!e.isComposing&&e.key==="Enter")$('[data-act="boardFind"]').click()};
 input.focus({preventScroll:true});suggest();detectWelcome();
}
function summarizeChanges(patch){
 let files=0,add=0,del=0;
 for(const l of patch.split("\n")){
  if(l.startsWith("diff --git "))files++;
  else if(l.startsWith("+")&&!l.startsWith("+++ "))add++;
  else if(l.startsWith("-")&&!l.startsWith("--- "))del++;
 }
 return {files,add,del,changed:!!patch};
}
function changeCount(s){
 if(!s)return "—";
 if(!s.changed)return cleanStatus();
 return `<span>${s.files}${t(" 个文件"," files")}</span><span class="plus-count">+${s.add}</span><span class="minus-count">−${s.del}</span>`;
}
function lastAgent(last){
 if(!last)return t("未分配","Unassigned");
 const agents=[...new Set(last.agents||last.team?.filter(a=>a[1]!=="mOne").map(a=>a[1]))];
 return agents.length?agents.join(" / "):last.agent;
}
function copyStatus(c){
 const d=state.task,active=d.copyId===c.id;
 const worker=inventory.workers.find(w=>w.id===c.id);
 if(worker||active&&taskLive()){
  const stopped=worker?worker.stopping:d.stopping,paused=worker?worker.paused:state.room?.members[state.room.current]?.paused;
  if(stopped)return ["hold",t("正在停止","Stopping")];
  if((worker||d).queued)return ["wait",t("排队中","Queued")];
  if(paused)return ["hold",t("已暂停","Paused")];
  return ["operating",t("正在工作","Working")];
 }
 if(c.applied||active&&d.page==="Applied")return ["ok",t("已写回","Applied")];
 if(c.problem||active&&d.blocked)return ["hold",t("需检查","Check copy")];
 if(d.recovery?.items.some(r=>r.copyId===c.id))return ["hold",t("有中断任务","Interrupted")];
 if(c.last?.status==="stopped")return ["hold",t("已停止","Stopped")];
 if(c.last?.status==="failed"||active&&d.error)return ["hold",t("任务异常","Task error")];
 if(c.stats?.changed)return ["wait",t("待验收","To review")];
 if(c.stats&&c.last?.status==="ok")return ["ok",t("已完成","Complete")];
 if(!c.stats)return ["",t("读取中","Reading")];
 return ["",t("空闲","Idle")];
}
function copyRow(c){
 const current=c.id===state.task.copyId;
 const [tone,status]=copyStatus(c);
 const last=c.last,agent=lastAgent(last);
 const title=last?.title||inventory.saves.find(s=>s.from===c.name&&s.base===c.base)?.title;
 const live=inventory.workers.find(w=>w.id===c.id);
 const sub=title||stamp(c.created);
 return `<div class="copy-line ${current?"is-current":""}" data-copy="${esc(c.name)}">
  <button class="copy-row" type="button" aria-pressed="${current}" data-act="boardSelect" data-value="${esc(c.id)}">
  <span class="copy-name"><i>${icon("branch",17)}</i><span><b class="ellipsis" title="${esc(c.name)}">${esc(copyTitle(c.name))}</b><small class="ellipsis" title="${esc(sub)}">${esc(sub)}</small></span></span>
  <span class="copy-agent ellipsis" title="${esc(agent)}">${esc(agent)}</span>
  <span class="copy-metrics">${live?esc(live.step||duration(live.elapsed)):current&&taskLive()?esc(state.task.events.at(-1)?.[1]||"—"):c.problem?t("无法读取","Unavailable"):changeCount(c.stats)}</span>
  <span class="copy-status ${tone}"><i></i>${status}</span></button>
  ${live?square("boardStop","stop",t("停止此副本的任务","Stop task"),teamValue(esc(c.id))):
   current?icon("check",17):icon("right",15)}
 </div>`;
}
function rowNodes(){
 return [...main.querySelectorAll(".copy-line")];
}
function redrawRow(c){
 const node=rowNodes().find(n=>n.dataset.copy===c.name);
 if(node){
  const focus=node.contains(document.activeElement);
  const holder=document.createElement("div");
  holder.innerHTML=copyRow(c);
  const next=holder.firstElementChild;
  if(next.innerHTML===node.innerHTML)return;
  node.replaceWith(next);
  if(focus)next.querySelector('[data-act=boardSelect]').focus({preventScroll:true});
 }
}
function boardActivity(d,live){
 if(live){
  const turn=d.chat.pending;
  return `<div class="work-live">
  <div class="between"><strong class="ellipsis">${esc(lastAgent(turn))} · ${esc(turn.prompt)}</strong><time id="elapsed"></time></div>
  ${turn.team?.length?`<div class="team-flow" id="liveTeam">${teamSteps(turn,d.events)}</div>`:""}
  <div class="work-progress"><span class="spinner"></span><span id="activity" role="status"></span></div>
  <div id="progress" class="timeline" hidden></div>
  ${state.room?roomDock():`<div class="actions">${button("stop",t("停止任务","Stop task"),"stop","danger")}</div>`}</div>`;
 }
 const editable=!d.blocked&&d.page!=="Applied";
 const pending=d.patch&&!d.blocked&&d.page!=="Applied";
 return `${d.notice?`<p class="hint break">${esc(d.notice)}</p>`:""}
 ${d.error?`<p class="hint bad break">${esc(d.error)}</p>`:""}
 ${draft.trim()&&editable?`<div class="board-draft"><span>${t("草稿","Draft")}</span><span class="ellipsis">${esc(draft)}</span>${square("boardActivity","edit",t("编辑","Edit"))}</div>`:""}
 <div class="copy-actions">
  ${editable&&state.online?button("teamAssign",d.chat.turns.some(turn=>turn.online)?t("指派接力","Hand off"):t("指派任务","Assign task"),"teamManage","primary"):""}
  ${editable&&state.online?button("teamHub",t("协作","Team"),"team","secondary"):""}
  ${editable&&state.online?button("raceSetup",t("双方案","Two options"),"race","secondary"):""}
  ${editable?button("boardCheck",t("本地检查","Check"),"shield","secondary"):""}
  ${button("boardPreview",t("预览页面","Preview"),"preview","secondary")}
  ${!d.blocked?button("boardSave",t("存档","Save"),"savePoint","secondary"):""}
  ${button("boardFolder",t("打开目录","Show folder"),"folder","quiet")}
  ${square("boardPath","copy",t("复制副本路径","Copy working path"))}
 </div>
 ${d.review||d.check?`<details class="work-result"><summary>${esc([d.review,d.finding,d.check===d.finding?"":d.check].filter(Boolean).join(" · "))}</summary><pre>${esc(d.log)}</pre></details>`:""}
 ${pending?`<details class="work-result edits"><summary>${t("文件改动","Changes")}<span class="copy-metrics">${changeCount(summarizeChanges(d.patch))}</span></summary>${diff(d.patch)}</details>`:""}
 ${d.page==="Applied"?`<div class="applied-bar">${icon("check")}${t("已写回原项目","Changes applied")}${button("refine",t("从最新版本继续","Continue from latest"),"next","secondary")}</div>`:""}
 ${pending||d.canRestore&&d.page==="Results"?`<div class="actions">
 ${d.canRestore&&d.page==="Results"?button("restore",t("恢复上次存档","Restore previous"),"undo","quiet"):""}
 ${pending?button("apply",t("核对并写回","Review & apply"),"check","primary"):""}</div>`:""}`;
}
function projectBoard(){
 const d=state.task;
 const pending=d.recovery?.items.length||0;
 const y=main.querySelector("#workbench")?.dataset.active===d.copyId?main.scrollTop:0;
 const inner=$("#copyList")?.scrollTop||0;
 main.innerHTML=`<section id="workbench" data-active="${esc(d.copyId)}">
  <div class="between page-title"><div class="heading-text"><h1 class="ellipsis">${esc(d.label)}</h1>
   <div class="project-loc"><b>${t("原项目","Source")}</b><bdi class="ellipsis" title="${esc(d.root)}">${esc(d.root)}</bdi></div></div>
  <div class="row">${square("boardRefresh","refresh",t("刷新副本","Refresh copies"))}
   ${button("boardSaves",t("存档记录","Saves"),"history","secondary")}
   ${button("boardNew",t("新建副本","New copy"),"plus","primary")}</div></div>
  ${pending?`<div class="recovery-bar">
   ${icon("history",17)}<strong>${pending}${t(" 项任务未结束"," unfinished tasks")}</strong>
   ${button("boardQueue",t("查看任务","View tasks"),"right","micro")}</div>`:""}
  ${d.recovery&&!d.recovery.available?`<p class="hint warn">${t("当前窗口无法保存任务进度。请检查本机存储或其他项目窗口。","Task recovery unavailable. Check local storage and other project windows.")}</p>`:""}
  <section class="copy-sheet">
  <div class="between section-label"><h2>${t("工作副本","Working copies")} <span id="totalCopies"></span></h2>
  ${button("boardCompare",t("对比副本","Compare copies"),"panels","micro")}</div>
  <div class="sheet-head"><span>${t("副本与任务","Copy & task")}</span><span>Agent</span><span>${t("改动","Changes")}</span><span>${t("状态","Status")}</span></div>
  <div id="copyList" aria-live="polite"><div class="board-loading"><i class="spinner"></i></div></div></section>
  <section class="current-work">
   <div class="between section-label"><h2 class="ellipsis">${esc(copyTitle(d.copy))}</h2>
    ${button("boardActivity",activityLabel(),"chat","micro")}</div>
   ${boardActivity(d,taskLive())}
   ${d.chat.temporary?`<p class="hint warn">${t("会话历史仅在本次打开期间有效。","History is temporary for this project.")}</p>`:""}
  </section></section>`;
 inventory=null;
 void loadCopies(d,inner,y).catch(err=>{if(d===state.task&&$("#copyList"))$("#copyList").innerHTML=`<p class="hint bad">${esc(err.message)}</p>`});
 if(taskLive())running();
}
async function loadCopies(d,inner,y){
 const list=$("#copyList");
 const data=await boardRpc("boardList");
 if(d!==state.task||!list?.isConnected)return;
 inventory=data;
 const active=boardItem();
 if(active&&!d.blocked)active.stats=summarizeChanges(d.patch);
 $("#totalCopies").textContent=data.copies.length;
 list.innerHTML=data.copies.map(copyRow).join("");
 list.scrollTop=inner;
 const selected=list.querySelector(".is-current");
 if(selected){
  const pos=selected.getBoundingClientRect(),bounds=list.getBoundingClientRect();
  if(pos.bottom>bounds.bottom)list.scrollTop+=pos.bottom-bounds.bottom;
  if(pos.top<bounds.top)list.scrollTop-=bounds.top-pos.top;
 }
 main.scrollTop=y;
 for(const c of data.copies){
  if(active===c||data.workers.some(w=>w.id===c.id))continue;
  await wait(25);
  while(busy&&list.isConnected)await wait(40);
  if(inventory!==data||!list.isConnected||state.task!==d||state.team||state.race)return;
  try{c.stats=await boardRpc("boardStats",copyRef(c))}
  catch{c.problem=true}
  if(inventory===data&&list.isConnected)redrawRow(c);
 }
}
function schedulePulse(){
 clearTimeout(pulseTimer);
 pulseTimer=setTimeout(async()=>{
  const d=state.task;
  if(!d||!state.background)return;
  if(busy||dialog.open||!panel.hidden||state.team||state.race){schedulePulse();return}
  try{
   const response=await boardRpc("boardPulse");
   if(d!==state.task)return;
   if(response.state){
    state=response.state;
    if(!dialog.open){render();toast(response.done.map(copyTitle).join(" · ")+t(" 已结束"," finished"))}
    return;
   }
   if(inventory&&onBoard()){
    inventory.workers=response.workers;
    for(const c of inventory.copies)if(response.workers.some(w=>w.id===c.id))redrawRow(c);
   }
  }catch(e){if(d===state.task&&!busy)toast(e.message)}
  if(d===state.task)schedulePulse();
 },850);
}

async function switchCopy(cmd,fields){
 const next=await boardRpc(cmd,fields);
 adoptCopy(next);
}
function adoptCopy(next){
 const old=state.task;
 if(old&&old.copyId!==next.task.copyId){
  if(draft||attachments.length)copyDrafts.set(old.copyId,{text:draft,files:attachments});
  else copyDrafts.delete(old.copyId);
  const restore=copyDrafts.get(next.task.copyId);
  draft=restore?.text||"";attachments=restore?.files||[];
  copyDrafts.delete(next.task.copyId);
 }
 state=next;comparison=null;showDesk("board");
}

function interruptedTasks(){
 const rows=state.task.recovery.items;
 const kinds={task:t("任务","Task"),check:t("本地检查","Check"),team:t("协作","Team"),race:t("双方案","Comparison")};
 drawer("boardQueue",t("中断任务","Interrupted tasks"),rows.map(r=>line("boardInspect",r.title,
  [copyTitle(r.copy),kinds[r.kind],interruptionStage(r),stamp(r.at)].join(" · "),
  r.started?"history":"branch",false,r.id)).join(""),true);
}
function interruptionStage(r){
 if(!r.started)return t("排队时退出","Left in queue");
 if(!r.step)return t("执行中断","Interrupted");
 const [step,round]=r.step;
 return (round?t("返工 ","Repair ")+round+" · ":"")+(step==="check"?t("本地检查","Local check"):roleLabel(step));
}
async function inspectTask(id){
 const r=state.task.recovery.items.find(row=>row.id===id);
 if(!r)return;
 const {prompt}=await boardRpc("boardInterrupted",{runId:id});
 const check=r.kind==="check";
 const current=r.copyId===state.task.copyId;
 const hasDraft=current?draft||attachments.length:copyDrafts.has(r.copyId);
 const item=teamValue(esc(id));
 const caption=check?t("打开副本","Open copy"):t("恢复到草稿","Restore draft");
 boardDialog(copyTitle(r.copy)+" · "+interruptionStage(r),`
  <p class="sub break">${esc([stamp(r.at),...r.agents,...r.sides].join(" · "))}</p>
  <pre id="interruptedPrompt">${esc(prompt)}</pre>
  ${r.started&&!check?`<p class="hint warn">${t("上次请求可能已发出。重新提交前请检查副本中的改动。","A request may already have been sent. Review the copy before resubmitting.")}</p>`:""}
  ${!check?`<p class="hint">${t("仅恢复需求文字。请重新选择成员、附件和上下文。","Restores task text only. Choose agents, files and context again.")}</p>`:""}
  ${!check&&hasDraft?`<p class="hint warn">${t("该副本已有草稿，请先处理草稿或复制这段需求。","This copy already has a draft. Finish it first or copy the text.")}</p>`:""}
  <div class="actions">
   ${button("boardClearEntry",t("移除记录","Dismiss"),"","quiet",item)}
   ${button("boardCopyEntry",t("复制","Copy"),"copy","secondary")}
   ${button("boardRecover",caption,"undo","primary",item+(!check&&hasDraft?" disabled":""))}</div>`);
}
async function newCopy(save){
 const d=state.task;
 const items=await boardRpc("boardList");
 const fork=!taskLive()&&!d.blocked&&d.page!=="Applied";
 if(d!==state.task)return;
 const origins=save?`<option value="save">${esc(save.title)} · ${esc(save.when)}</option>`:
 `<option value="main">${t("原项目当前版本","Current source files")}</option>
 ${fork?`<option value="fork">${esc(copyTitle(d.copy))} · ${t("包含未写回的改动","Include pending edits")}</option>`:""}`;
 modal(save?t("从存档新建副本","New copy from save"):t("新建副本","New copy"),
  `<label class="field" for="copyFrom">${t("起点","Start from")}</label><select id="copyFrom" data-save="${save?.id||""}">${origins}</select>
  <label class="field" for="copyName">${t("副本名称","Copy name")}</label><input id="copyName" spellcheck="false" maxlength="48" value="${esc(items.next)}">
  <p class="pad sub">${t("英文、数字、短横线或下划线，首位用字母或数字。","Use letters A–Z, digits, hyphens or underscores. Start with a letter or digit.")}</p>`,
  "boardCreate",t("创建并打开","Create & open"));
 $("#copyName").select();bindBoardEnter("#copyName","boardCreate");
}
function bindBoardEnter(selector,action){
 $(selector).onkeydown=e=>{if(e.key==="Enter"&&!e.isComposing){e.preventDefault();dialog.querySelector(`[data-act="${action}"]`).click()}};
}
async function openSaves(){
 const d=state.task;
 const data=await boardRpc("boardList");
 if(d!==state.task)return;
 inventory=data;
 const filters=[...new Set(data.saves.map(s=>s.from))];
 drawer("boardSaves",t("存档记录","Saved versions"),`<div class="row">
 <select id="saveSource" aria-label="${t("来源副本","Source copy")}"><option value="">${t("全部副本","All copies")}</option>
 ${filters.map(k=>`<option value="${esc(k)}">${esc(copyTitle(k))}</option>`).join("")}</select>
 ${taskLive()||d.blocked?"":button("boardSave",t("存档","Save"),"savePoint","secondary")}</div>
 <div id="saveList"></div>`,true);
 const filter=()=>{
  const name=$("#saveSource").value;
  $("#saveList").innerHTML=data.saves.filter(s=>!name||s.from===name).map(s=>`<article class="save-item">
  <div><span class="save-dot"></span><b class="break">${esc(s.title)}</b></div>
  <small>${esc(copyTitle(s.from))} · ${esc(s.when)}</small>
  ${button("boardLoad",t("从这里新建副本","Branch from here"),"branch","micro",teamValue(s.id))}</article>`).join("")||
  `<p class="hint">${t("暂无存档","No saved versions")}</p>`;
 };
 $("#saveSource").onchange=filter;filter();
}
function boardDialog(title,content){
 dialog.onscroll=null;dialog.dataset.dismiss="close";
 dialog.innerHTML=`<section class="comparison">
  <div class="between"><h2>${esc(title)}</h2>${square("close","close",t("关闭","Close"))}</div>
  ${content}<p class="hint bad break" hidden id="dangerMessage"></p></section>`;
 if(!dialog.open)dialog.showModal();
 dialog.scrollTop=0;
}
function comparisonSides(){
 const rows=comparison.rows;
 return [0,1].map(i=>rows.find(v=>v.id===$("#side"+i).value));
}
async function compareCopies(){
 const d=state.task;
 const data=await boardRpc("boardList");
 if(d!==state.task)return;
 const rows=data.copies.filter(c=>!(taskLive()&&c.id===d.copyId)&&!data.workers.some(w=>w.id===c.id));
 const hasPeer=c=>rows.some(b=>b.id!==c.id&&c.base===b.base);
 const a=rows.find(c=>c.id===d.copyId&&hasPeer(c))||rows.find(hasPeer);
 if(!a){
  modal(t("对比副本","Compare copies"),`<p class="pad">${t("需要两个起点相同且已停止工作的副本。","Choose two idle copies with the same starting version.")}</p>`,
   "boardNew",t("新建副本","New copy"));return;
 }
 comparison={rows};
 const b=rows.find(c=>c.id!==a.id&&c.base===a.base);
 const choose=(c,index)=>`<select id="side${index}" aria-label="${index===0?t("左侧副本","Left copy"):t("右侧副本","Right copy")}">
  ${rows.map(r=>`<option value="${esc(r.id)}" ${r.id===c.id?"selected":""}>${esc(copyTitle(r.name))}</option>`).join("")}</select>`;
 boardDialog(t("对比副本","Compare copies"),`<div class="compare-head"><div class="row">${choose(a,0)}${icon("next",14)}${choose(b,1)}</div>
 <div class="compare-tabs">${[["both",t("各自改动","Changes")],["delta",t("两版差异","Delta")],["pages",t("页面预览","Preview")]].map(([key,title])=>button("boardTab",title,"","",teamValue(key))).join("")}</div></div>
 <div id="compareBody"></div><div id="compareFoot" class="compare-grid"></div>`);
 const change=()=>drawComparison(comparison.tab);
 $("#side0").onchange=()=>{
  const [left,right]=comparisonSides();
  if(left.base!==right.base||left===right)$("#side1").value=rows.find(c=>c.base===left.base&&c!==left)?.id||"";
  change();
 };
 $("#side1").onchange=change;
 await drawComparison("both");
}
async function drawComparison(tab){
 const box=$("#compareBody");
 if(!box)return;
 const [a,b]=comparisonSides(),token={};
 comparison.token=token;comparison.tab=tab;
 const valid=()=>box.isConnected&&dialog.open&&comparison?.token===token;
 dialog.querySelectorAll("[data-act=boardTab]").forEach(el=>el.setAttribute("aria-pressed",String(el.dataset.value===tab)));
 const foot=$("#compareFoot");foot.replaceChildren();
 box.innerHTML='<div class="board-loading"><i class="spinner"></i></div>';
 const warning=(message)=>box.innerHTML=`<p class="hint">${esc(message)}</p>`;
 if(!a||!b||a===b||a.base!==b.base){warning(t("选择两个起点相同的不同副本","Select two different copies with the same base"));return}
 const sides=[a,b];
 try{
  if(tab==="pages"){
   box.innerHTML=`<div class="compare-grid"><div id="previewLeft"></div><div id="previewRight"></div></div>${previewNote()}`;
   await Promise.all([previewPage(a,$("#previewLeft")),previewPage(b,$("#previewRight"))]);
  }else{
   const result=await boardRpc("boardCompare",{left:copyRef(a),right:copyRef(b)});
   if(!valid())return;
   const delta=(patch,label)=>`<article class="compare-pane"><div class="between"><strong class="ellipsis">${esc(label)}</strong><span class="copy-metrics">${changeCount(summarizeChanges(patch))}</span></div>
    ${patch?diff(patch):`<div class="no-edits">${icon("check")}${t("内容一致","No differences")}</div>`}</article>`;
   box.innerHTML=tab==="both"?`<div class="compare-grid">${delta(result.left,copyTitle(a.name))}${delta(result.right,copyTitle(b.name))}</div>`:
    delta(result.delta,a.name+" → "+b.name);
  }
  if(valid())foot.innerHTML=sides.map(c=>button("boardSelect",c.id===state.task.copyId?t("返回 ","Back to ")+copyTitle(c.name):t("打开 ","Open ")+copyTitle(c.name),"branch","secondary",teamValue(esc(c.id)))).join("");
 }catch(e){if(valid())warning(e.message)}
}
function previewNote(){
 return `<p class="preview-note">${t("静态预览 · 未运行脚本或联网","Static preview · scripts and network disabled")}</p>`;
}
async function previewPage(row,node){
 const cmd=copyRef(row);
 node.innerHTML='<div class="board-loading"><i class="spinner"></i></div>';
 try{
  const data=await boardRpc("boardPreview",cmd);
  if(!node.isConnected)return;
  const tree=new DOMParser().parseFromString(data.html,"text/html");
  // The document never joins the host DOM. Use a sandbox with no capabilities,
  // no scripts, navigation or network, even for copies written by agents.
  tree.querySelectorAll("script,noscript,iframe,frame,object,embed,base,meta,template,svg animate,svg set").forEach(el=>el.remove());
  const base=data.name.slice(0,data.name.lastIndexOf("/")+1);
  let bytes=0;
  for(const el of [...tree.querySelectorAll('link[rel=stylesheet],img[src]')].slice(0,24)){
   if(!node.isConnected)return;
   if(bytes>4*1024*1024)break;
   const raw=el.getAttribute("href")||el.getAttribute("src")||"";
   if(!raw||raw.startsWith("//")||raw.includes(":"))continue;
   try{
    const path=decodeURIComponent(raw.split(/[?#]/)[0]);
    const asset=path.startsWith("/")?path.slice(1):base+path.replace(/^(\.\/)+/,"");
    const r=await boardRpc("boardPreview",{...cmd,asset});
    if(el.localName==="link"&&r.style){
     bytes+=r.style.length;
     const style=tree.createElement("style");style.textContent=r.style;el.replaceWith(style);
    }else if(el.localName==="img"&&r.bytes){
     bytes+=r.bytes.length;
     let body="";
     for(let i=0;i<r.bytes.length;i+=8192)body+=String.fromCharCode(...r.bytes.slice(i,i+8192));
     el.src="data:image/"+asset.split(".").pop().toLowerCase().replace(/^jpg$/,"jpeg")+";base64,"+btoa(body);
    }
   }catch{}
  }
  if(!node.isConnected)return;
  tree.querySelectorAll("link").forEach(el=>el.remove());
  for(const el of tree.querySelectorAll("*")){
   for(const attr of [...el.attributes]){
    if(/^on|^(href|xlink:href|srcset|action|formaction|autofocus|ping|target|srcdoc)$/i.test(attr.name)||
     (attr.name==="src"&&!/^data:image\//i.test(attr.value)))el.removeAttribute(attr.name);
   }
  }
  const frame=document.createElement("iframe");
  frame.setAttribute("sandbox","");frame.title=copyTitle(row.name);
  frame.referrerPolicy="no-referrer";
  frame.src="data:text/html;charset=utf-8,"+encodeURIComponent(`<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'">${tree.documentElement.outerHTML}`);
  node.replaceChildren(frame);
 }catch(e){if(node.isConnected)node.innerHTML=`<p class="hint">${esc(e.message)}</p>`}
}

async function boardAction(action,value,source){
 const d=state.task;
 switch(action){
  case "boardQueue":interruptedTasks();return;
  case "boardInspect":await inspectTask(value);return;
  case "boardCopyEntry":await copyText($("#interruptedPrompt").textContent);return;
  case "boardClearEntry":
   modal(t("移除这条记录？","Dismiss this record?"),`<p class="hint">${t("副本和存档都会保留。","Copies and saves are kept.")}</p>`,"boardForget",t("移除","Dismiss"));
   dialog.querySelector("[data-act=boardForget]").dataset.value=value;return;
  case "boardForget":
   await update("boardForget",{revision:state.revision,runId:value});
   if(state.task.recovery.items.length)interruptedTasks();return;
  case "boardRecover":{
   const r=d.recovery.items.find(row=>row.id===value);
   if(!r)return;
   if(r.kind!=="check"&&(r.copyId===d.copyId?draft||attachments.length:copyDrafts.has(r.copyId)))throw Error(t("已有草稿","Draft already exists"));
   const recovered=await boardRpc("boardRecover",{runId:value});
   adoptCopy(recovered.state);
   if(r.kind!=="check"){draft=recovered.prompt;render()}
   toast(recovered.changed?t("副本已有变化，请先核对文件改动","Files changed. Review the diff first."):
    r.kind==="check"?t("可重新运行本地检查","Ready to check again"):t("已恢复到草稿","Draft restored"));return;
  }
  case "boardPalette":commands();return;
  case "boardHome":showDesk("board");return;
  case "boardActivity":showDesk("activity");return;
  case "boardFind":{
   const text=draft.trim().replace(/^"|"$/g,"");
   if(/^[a-z]:[\\/]/i.test(text)){draft="";await openProject(text);return}
   await send();return;
  }
  case "boardSample":clearDraft();await update("boardSample",{revision:state.revision});return;
  case "boardRefresh":await switchCopy("boardSwitch",{copyId:d.copyId,name:d.copy});return;
  case "boardSelect":{
   const row=(dialog.open?comparison?.rows:inventory?.copies)?.find(c=>c.id===value);
   if(!row)return;
   await switchCopy("boardSwitch",copyRef(row));return;
  }
  case "boardStop":await boardRpc("boardStop",{copyId:value});return;
  case "boardFolder":await boardRpc("boardFolder",{copyId:d.copyId});return;
  case "boardPath":await copyText(d.work);return;
  case "boardNew":await newCopy();return;
  case "boardCreate":{
   const el=$("#copyFrom"),name=$("#copyName").value.trim();
   await switchCopy("boardNew",{copyId:d.copyId,name,from:el.value,save:el.dataset.save});return;
  }
  case "boardSave":{
   modal(t("保存副本 ","Save copy ")+d.copy,
    `<label for="saveTitle" class="field">${t("存档名称","Save title")}</label>
    <input id="saveTitle" maxlength="48" placeholder="${t("留空快速存档","Leave blank for a quick save")}">`,"boardCommit",t("存档","Save"));
   $("#saveTitle").focus();bindBoardEnter("#saveTitle","boardCommit");return;
  }
  case "boardCommit":{
   const reopen=section==="boardSaves";
   await update("boardSave",{revision:state.revision,copyId:d.copyId,title:$("#saveTitle").value.trim()});
   if(reopen)await openSaves();toast(t("已存档 ","Saved ")+copyTitle(d.copy));return;
  }
  case "boardSaves":await openSaves();return;
  case "boardLoad":await newCopy(inventory.saves.find(s=>s.id===value));return;
  case "boardCheck":await update("boardCheck",{revision:state.revision});return;
  case "boardCompare":await compareCopies();return;
  case "boardTab":await drawComparison(value);return;
  case "boardPreview":
   boardDialog(t("页面预览","Page preview")+" · "+copyTitle(d.copy),`<div id="previewSingle"></div>${previewNote()}`);
   await previewPage({name:d.copy,id:d.copyId},$("#previewSingle"));return;
 }
}
