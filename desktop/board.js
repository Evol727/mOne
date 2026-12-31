"use strict";

// The selected copy, rather than a conversation, owns the working view.
let deskView="board",inventory=null,projectPath="",comparison=null;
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
 const root=projectKey();
 if(root!==projectPath){
  projectPath=root;recentRuns.clear();taskScope="all";pageMemory.clear();copyDrafts.clear();readingPositions.clear();inventory=null;deskView="board";comparison=null;
 }
 scheduleTasks();
}
function showDesk(view){
 hide();if(dialog.open)dialog.close();
 deskView=view;render();
}
// A folder built from the same stacked sheets used for working copies.
function folderDrawing(){
 return `<svg class="folio" viewBox="0 0 340 276" aria-hidden="true" fill="none" stroke-linejoin="round">
  <path class="guides" d="M8 190 310 38M12 126 305 273M26 242 325 92M44 58 328 200M82 31V228M258 40V243"/>
  <path class="crosses" d="M15 65h12m-6-6v12M319 214h12m-6-6v12M62 250h9m-4.5-4.5v9M278 20h10m-5-5v10"/>
  <g class="base-plane" stroke="currentColor" stroke-width="1.5">
   <path d="M36 173 179 101 303 163v8L160 243 36 181Z" fill="currentColor"/>
   <path d="M36 173 179 101 303 163 160 235Z" fill="var(--sheet)"/>
   <path d="M172 233 208 215" stroke="var(--sheet)" stroke-width="2"/>
  </g>
  <g class="mid-plane" stroke="currentColor" stroke-width="1.5">
   <path fill="var(--sheet)" d="M36 140 179 68 303 130v6L160 208 36 146Z"/>
   <path d="M36 140 160 202 303 130M160 202v6"/>
   <path d="M75 145 151 183m-64-44 76 38m-31-28 43 22" opacity=".45"/>
  </g>
  <g class="top-plane">
   <path d="M36 100 87 74l24 2 84-42 108 54v7L160 167 36 105Z" fill="#123d91" stroke="#123d91" stroke-width="2"/>
   <path d="M36 99 87 73l24 2 84-42 108 54-143 72Z" fill="#285fe4" stroke="#285fe4" stroke-width="2"/>
   <path d="m37 100 123 62 142-72" stroke="#8bbaff" stroke-width="1.5"/>
   <path d="m131 95 40 20m-25-13c28 14 35-17 62-3" stroke="#fff" stroke-width="4"/>
   <g stroke="#fff" stroke-width="3" fill="#285fe4"><ellipse cx="128" cy="93" rx="7" ry="4"/><ellipse cx="175" cy="117" rx="7" ry="4"/><ellipse cx="212" cy="101" rx="7" ry="4"/></g>
   <path d="m172 144 41-21" stroke="#71f0d5" stroke-width="3"/>
  </g>
 </svg>`;
}
function projectHome(){
 const fromProject=!!$("#workbench");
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
 <button class="open-folder" data-act="browse">
  ${folderDrawing()}<span>${t("打开文件夹","Open folder")}${icon("next",19)}</span>
 </button>
 <div class="library">
 <div class="between page-title"><h1>${t("我的项目","My projects")}</h1>
 ${button("folder",t("全部项目","All projects"),"project","micro")}</div>
 <div class="project-search">${icon("search",18)}
 <input id="prompt" type="text" maxlength="8000" autocomplete="off" spellcheck="false" aria-label="${t("查找项目","Find a project")}" placeholder="${t("搜索项目、粘贴路径或输入任务","Search projects, paste a path or describe a task")}">
 <span class="ellipsis" id="projectLabel"></span>${square("boardFind","next",t("打开","Open"))}</div>
 <div id="hits"></div>
 <div class="home-rows">
 ${cards?`<div class="section-label"><h2>${t("最近打开","Recently opened")}</h2></div>
 <div class="project-grid">${cards}</div>`:""}
 ${!cards&&!state.prefs?.guided?welcome():""}
 </div></div></section>`;
 const input=$("#prompt");input.value=draft;
 input.oninput=()=>{draft=input.value;suggest()};
 input.onkeydown=e=>{
  if(e.isComposing)return;
  if(e.key==="Enter")$('[data-act="boardFind"]').click();
  if(e.key==="ArrowDown"){
   const first=$("#hits button")||$(".project-tile button")||$("#welcome .line");
   if(first){e.preventDefault();first.focus()}
  }
 };
 $(".projects-home").addEventListener("keydown",e=>{
  if(e.isComposing||!e.target.matches("#hits .line,.project-tile [data-act=open],#welcome .line"))return;
  const options=[...main.querySelectorAll($("#hits button")?"#hits .line":".project-tile [data-act=open],#welcome .line")];
  const i=options.indexOf(e.target);
  if(e.key==="Escape"||e.key==="ArrowUp"&&i===0){e.preventDefault();input.focus()}
  if(e.key==="ArrowDown"||e.key==="ArrowUp"){
   e.preventDefault();options[i+(e.key==="ArrowDown"?1:-1)]?.focus();
  }
 });
 input.focus({preventScroll:true});suggest();detectWelcome();
 if(fromProject)moveIntoPlace($(".projects-home"),-8,0,.78);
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
 if(c.stats?.changed)return ["wait",t("待审查","Review")];
 if(c.stats&&c.last?.status==="ok")return ["ok",t("已完成","Complete")];
 if(!c.stats)return ["",t("读取中","Reading")];
 return ["",t("空闲","Idle")];
}
function copyRow(c){
 const current=c.id===state.task.copyId;
 const [tone,status]=copyStatus(c);
 const last=c.id===state.task.copyId&&taskLive()?state.task.chat.pending:c.last,agent=lastAgent(last);
 const title=last?.title||last?.prompt||inventory.saves.find(s=>s.from===c.name&&s.base===c.base)?.title;
 const live=inventory.workers.find(w=>w.id===c.id);
 const sub=title||stamp(c.created);
 const progress=live?live.step||duration(live.elapsed):current&&taskLive()?state.task.events.at(-1)?.[1]:null;
 return `<div class="copy-line ${current?"is-current":""}" data-copy="${esc(c.name)}">
  <button class="copy-row" type="button" aria-pressed="${current}" title="${esc(copyTitle(c.name)+" · "+status)}" data-act="boardSelect" data-value="${esc(c.id)}">
   <b class="ellipsis" title="${esc(copyTitle(c.name))}"><span class="copy-prefix">${t("副本 ","Copy ")}</span>${esc(c.name)}</b>
   <span class="copy-status ${tone}"><i></i>${status}</span>
   <small class="ellipsis" title="${esc(sub)}">${esc(progress||sub)}</small>
   <span class="copy-agent ellipsis" title="${esc(agent)}">${esc(agent)}</span>
   <span class="copy-metrics">${c.problem?t("无法读取","Unavailable"):changeCount(c.stats)}</span></button>
  ${live?square("boardStop","stop",t("停止此副本的任务","Stop task"),teamValue(esc(c.id))):""}
  <i class="copy-pin" aria-hidden="true"></i>
 </div>`;
}
function rowNodes(){
 return [...main.querySelectorAll(".copy-line")];
}
function redrawRow(c,node=rowNodes().find(n=>n.dataset.copy===c.name)){
 if(node){
  const holder=document.createElement("div");
  holder.innerHTML=copyRow(c);
  const next=holder.firstElementChild;
  node.className=next.className;
  const button=node.firstElementChild,target=next.firstElementChild;
  button.title=target.title;
  button.setAttribute("aria-pressed",target.getAttribute("aria-pressed"));
  if(button.innerHTML!==target.innerHTML)button.replaceChildren(...target.childNodes);
  const stop=node.querySelector(".square"),replacement=next.querySelector(".square");
  if(!stop&&replacement)node.insertBefore(replacement,node.lastElementChild);
  if(stop&&!replacement){
   if(document.activeElement===stop)button.focus({preventScroll:true});
   stop.remove();
  }
 }
}
// Align one hunk by context. Only the compact preview is abbreviated.
// The disclosure and final approval always use the unmodified patch.
function changeExcerpt(part){
 let left=0,right=0,started=false;
 const rows=[],removed=[],added=[];
 function flush(){
  for(let i=0;i<Math.max(removed.length,added.length);i++)rows.push([removed[i],added[i]]);
  removed.length=added.length=0;
 }
 for(const line of part.split("\n")){
  const hunk=line.match(/^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/);
  if(hunk){
   if(started)break;
   left=Number(hunk[1]);right=Number(hunk[2]);started=true;
  }else if(started){
   const text=line.slice(1);
   if(line[0]==="-"){if(removed.length<8)removed.push([left,text,"removed"]);left++}
   if(line[0]==="+"){if(added.length<8)added.push([right,text,"added"]);right++}
   if(line[0]===" "){
    flush();
    rows.push([[left++,text],[right++,text]]);
    if(rows.length>=8)break;
   }
  }
 }
 flush();
 if(!rows.length)return "";
 function cell(row){
  if(!row)return '<span class="missing"></span>';
  const [n,text,tone=""]=row;
  return `<span class="${tone}"><i>${n}</i><code class="ellipsis">${tone==="removed"?"− ":tone==="added"?"+ ":"  "}${esc(text)}</code></span>`;
 }
 return `<span class="excerpt">
  <b>${t("原始版本","Base")}</b><b>${esc(copyTitle(state.task.copy))}</b>
  ${rows.slice(0,8).map(pair=>pair.map(cell).join("")).join("")}
 </span>`;
}
function changedFiles(patch){
 const files=patch.split(/\n(?=diff --git )/);
 const total=summarizeChanges(patch);
 return `<section class="changes"><div class="between"><h3>${t("文件改动","Changes")}</h3><span class="copy-metrics">${changeCount(total)}</span></div>
 ${files.map(part=>{
  const header=part.split("\n",1)[0],name=header.match(/^diff --git a\/(.+) b\/\1$/)?.[1]||header;
  const {add,del}=summarizeChanges(part);
  return `<details class="edits"><summary><span class="file-label">${icon("right",14)}${icon("file",17)}<bdi class="ellipsis" title="${esc(name)}">${esc(name)}</bdi>
   ${files.length>1?`<span class="copy-metrics"><span class="plus-count">+${add}</span><span class="minus-count">−${del}</span></span>`:""}</span>
   ${files.length===1?changeExcerpt(part):""}</summary>${diff(part)}</details>`;
 }).join("")}</section>`;
}
function boardActivity(d,live){
 if(live){
  const turn=d.chat.pending;
  return `<div class="work-live">
  <div class="between"><strong class="ellipsis">${esc(lastAgent(turn))} · ${esc(turn.prompt)}</strong><time id="elapsed"></time></div>
  ${turn.team?.length?`<div class="team-flow" id="liveTeam">${teamSteps(turn,d.events)}</div>`:""}
  <div class="work-progress"><span class="spinner"></span><span id="activity" role="status"></span></div>
  <div id="progress" class="timeline" hidden></div>
  ${state.room?roomDock():taskControls()}</div>`;
 }
 const editable=!d.blocked&&d.page!=="Applied";
 const pending=d.patch&&editable;
 return `<div class="work-scroll">
 ${d.notice?`<p class="hint break">${esc(d.notice)}</p>`:""}
 ${d.error?`<p class="hint bad break">${esc(d.error)}</p>`:""}
 ${draft.trim()&&editable?`<div class="board-draft"><span>${t("草稿","Draft")}</span><span class="ellipsis">${esc(draft)}</span>${square("boardActivity","edit",t("编辑","Edit"))}</div>`:""}
 ${d.review||d.check?`<details class="work-result"><summary>${esc([d.review,d.finding,d.check===d.finding?"":d.check].filter(Boolean).join(" · "))}</summary><pre>${esc(d.log)}</pre></details>`:""}
 ${pending?changedFiles(d.patch):editable?`<div class="clean-copy">
  ${folderDrawing()}<strong>${t("暂无文件改动","No changes")}</strong>
  ${button("boardFolder",t("打开副本目录","Open working folder"),"folder","micro")}
 </div>`:""}
 ${d.page==="Applied"?`<div class="applied-bar">${icon("check")}${t("已写回原项目","Changes applied")}${button("refine",t("从最新版本继续","Continue from latest"),"next","secondary")}</div>`:""}
 </div>
 <div class="file-tools">
  ${editable?button("boardCheck",t("本地检查","Check"),"shield","quiet"):""}
  ${button("boardPreview",t("预览页面","Preview"),"preview","quiet")}
  ${!d.blocked?button("boardSave",t("存档","Save"),"savePoint","quiet"):""}
  <span class="push"></span>
  ${d.canRestore&&d.page==="Results"?button("restore",t("恢复存档","Restore"),"undo","quiet"):""}
  ${pending?button("apply",t("核对并写回","Review & apply"),"check","primary"):""}
 </div>`;
}
function handleCopyKeys(e){
 if(e.altKey||e.ctrlKey||e.metaKey||e.shiftKey||!e.target.matches(".copy-row"))return;
 const buttons=[...e.currentTarget.querySelectorAll(".copy-row")];
 const i=buttons.indexOf(e.target);
 const target={ArrowUp:i-1,ArrowDown:i+1,Home:0,End:buttons.length-1}[e.key];
 if(target===undefined)return;
 e.preventDefault();
 if(busy||!buttons[target])return;
 buttons[target].focus({preventScroll:true});
 buttons[target].scrollIntoView({block:"nearest"});
 buttons[target].click();
}
// Keep the reading position per working copy, never the patch content.
const readingPositions=new Map();
function rememberPosition(board){
 const scroll=board.querySelector(".work-scroll");
 if(!scroll)return;
 const files=new Map();
 for(const el of scroll.querySelectorAll(".edits[open]")){
  const diff=el.querySelector(".diff");
  files.set(el.querySelector("bdi").textContent,[diff.scrollTop,diff.scrollLeft]);
 }
 readingPositions.set(board.dataset.active,{top:scroll.scrollTop,files,log:!!scroll.querySelector(".work-result[open]")});
}
function restorePosition(work,id){
 const scroll=work.querySelector(".work-scroll"),saved=readingPositions.get(id);
 if(!saved||!scroll)return;
 if(saved.log&&scroll.querySelector(".work-result"))scroll.querySelector(".work-result").open=true;
 for(const el of scroll.querySelectorAll(".edits")){
  const pos=saved.files.get(el.querySelector("bdi").textContent);
  if(!pos)continue;
  el.open=true;
  el.querySelector(".diff").scrollTo(pos[1],pos[0]);
 }
 scroll.scrollTop=saved.top;
}
function projectBoard(){
 const d=state.task,pending=d.recovery?.items.length||0;
 const opening=!!$(".projects-home");
 let board=$("#workbench");
 const sameProject=board&&board.dataset.project===d.root&&board.lang===document.documentElement.lang;
 const sameCopy=sameProject&&board.dataset.active===d.copyId;
 const active=board?.querySelector(".is-current");
 const previousY=active?.getBoundingClientRect().top;
 if(!sameProject){
  main.innerHTML=`<section id="workbench">
   <div id="projectHead">
    ${square("new","back",t("返回项目列表","Back to projects"))}
    <button class="project-name" data-act="folder" title="${esc(d.root)}"><span class="ellipsis">${esc(d.label)}</span>${icon("down",14)}</button>
    <bdi class="ellipsis project-loc" title="${esc(d.root)}">${esc(d.root)}</bdi>
    ${square("boardRefresh","refresh",t("刷新副本","Refresh copies"))}
    ${button("boardSaves",t("存档记录","Saves"),"history","quiet")}
    ${button("boardNew",t("新建副本","New copy"),"plus","secondary")}
   </div>
   <div id="notices"></div>
   <div class="work-columns">
    <section class="copy-sheet">
     <div class="sheet-head">
      ${square("toggleRail","panels",t("折叠或展开副本栏","Toggle copies"),`aria-pressed="${document.documentElement.hasAttribute("data-compact")}"`)}
      <h2>${t("工作副本","Copies")} <span id="totalCopies"></span></h2>
      ${button("boardCompare",t("对比","Compare"),"race","micro",`title="${t("对比副本","Compare copies")}"`)}
     </div>
     <div id="copyList" role="group" aria-label="${t("工作副本","Working copies")}"><div class="board-loading"><i class="spinner"></i></div></div>
    </section>
    <section class="current-work"></section>
   </div></section>`;
  board=$("#workbench");board.dataset.project=d.root;board.lang=document.documentElement.lang;
  $("#copyList").onkeydown=handleCopyKeys;
 }else rememberPosition(board);
 board.dataset.active=d.copyId;
 $("#notices").innerHTML=`
  ${pending?`<div class="recovery-bar">
   ${icon("history",17)}<strong>${pending}${t(" 项任务未结束"," unfinished tasks")}</strong>
   ${button("boardQueue",t("查看任务","View tasks"),"right","micro")}</div>`:""}
  ${d.recovery&&!d.recovery.available?`<p class="hint warn">${t("当前窗口无法保存任务进度。请检查本机存储或其他项目窗口。","Task recovery unavailable. Check local storage and other project windows.")}</p>`:""}`;
 const work=$(".current-work"),live=taskLive();
 const activity=deskView==="activity",wasActivity=!!work.querySelector(".thread");
 const focus=work.contains(document.activeElement)?document.activeElement.dataset.act:null;
 work.innerHTML=`<div class="work-heading">
  <h1 class="ellipsis" title="${esc(copyTitle(d.copy))}">${esc(copyTitle(d.copy))}</h1>
  ${activity||live||d.patch||d.blocked||d.page==="Applied"?square("boardFolder","folder",t("打开副本目录","Show folder")):""}
  ${square("boardPath","copy",t("复制副本路径","Copy working path"))}
  <span class="push"></span>
  ${d.canUndoMerge?button("boardUndo",t("撤销合并","Undo merge"),"undo","micro"):""}
  ${activity?button("boardHome",t("返回副本","Back to copy"),"back","micro"):button("boardActivity",activityLabel(),"chat","micro")}
 </div>`;
 if(activity)conversation(work);
 else{
  work.insertAdjacentHTML("beforeend",`
 ${!live&&!d.blocked&&d.page!=="Applied"&&state.online?`<div class="copy-actions">
  ${button("teamAssign",d.chat.turns.some(turn=>turn.online)?t("指派接力","Hand off"):t("指派任务","Assign task"),"teamManage","primary")}
  ${button("teamHub",t("协作","Team"),"team","quiet")}
  ${button("raceSetup",t("双方案","Compare models"),"race","quiet")}
 </div>`:""}
 ${d.chat.temporary?`<p class="hint warn">${t("会话历史仅在本次打开期间有效。","History is temporary for this project.")}</p>`:""}
 ${boardActivity(d,live)}`);
  restorePosition(work,d.copyId);
 }
 if(sameCopy&&focus)work.querySelector(`[data-act="${CSS.escape(focus)}"]`)?.focus({preventScroll:true});
 if(sameProject&&(!sameCopy||activity!==wasActivity)){
  const body=work.querySelector(".work-scroll,.work-live,.thread");
  moveIntoPlace(body,0,4,.7);
 }
 if(opening)moveIntoPlace(board,8,0,.78);
 if(!sameProject)inventory=null;
 else if(inventory&&!sameCopy){
  const rows=rowNodes();
  inventory.copies.forEach((c,i)=>{
   if(rows[i]===active||c.id===d.copyId)redrawRow(c,rows[i]);
  });
  const pin=$(".is-current .copy-pin");
  if(pin&&previousY!=null)moveIntoPlace(pin,0,previousY-pin.parentElement.getBoundingClientRect().top,1);
 }
 void loadCopies(d,!sameCopy).catch(err=>{
  if(d===state.task&&$("#copyList")){
   inventory=null;$("#totalCopies").textContent="";
   $("#copyList").innerHTML=`<p class="hint bad">${esc(err.message)}</p>`;
  }
 });
 if(!activity&&live)running();
}
async function loadCopies(d,reveal){
 const list=$("#copyList");
 const data=await boardRpc("boardList");
 if(d!==state.task||!list?.isConnected)return;
 // Keep the last counts visible while fresh stats arrive. Always recheck each copy.
 const previous=new Map(inventory?.copies.map(c=>[c.id,c.stats]));
 inventory=data;
 const active=boardItem();
 for(const c of data.copies)c.stats=previous.get(c.id);
 if(active&&!d.blocked)active.stats=summarizeChanges(d.patch);
 $("#totalCopies").textContent=data.copies.length;
 refreshTasks();
 const rows=rowNodes();
 if(rows.length===data.copies.length&&rows.every((el,i)=>el.firstElementChild.dataset.value===data.copies[i].id)){
  data.copies.forEach((c,i)=>redrawRow(c,rows[i]));
 }else{
  const focused=list.contains(document.activeElement),inner=list.scrollTop;
  list.innerHTML=data.copies.map(copyRow).join("");
  list.scrollTop=inner;
  if(focused)list.querySelector(".is-current .copy-row")?.focus({preventScroll:true});
 }
 const selected=list.querySelector(".is-current");
 if(selected&&reveal){
  const pos=selected.getBoundingClientRect(),bounds=list.getBoundingClientRect();
  if(pos.bottom>bounds.bottom)list.scrollTop+=pos.bottom-bounds.bottom;
  if(pos.top<bounds.top)list.scrollTop-=bounds.top-pos.top;
 }
 for(const c of data.copies){
  if(active===c||data.workers.some(w=>w.id===c.id))continue;
  await wait(25);
  while(busy&&list.isConnected)await wait(40);
  if(inventory!==data||!list.isConnected||state.task!==d||state.team||state.race)return;
  try{c.stats=await boardRpc("boardStats",copyRef(c))}
  catch{c.problem=true}
  if(inventory===data&&list.isConnected){redrawRow(c);refreshTasks()}
 }
}
async function switchCopy(cmd,fields){
 const next=await boardRpc(cmd,fields);
 adoptCopy(next,cmd==="boardSwitch"&&!dialog.open?deskView:"board");
}
function adoptCopy(next,view="board",keepReview=false){
 const old=state.task;
 if(old&&old.copyId!==next.task.copyId){
  if(draft||attachments.length)copyDrafts.set(old.copyId,{text:draft,files:attachments});
  else copyDrafts.delete(old.copyId);
  const restore=copyDrafts.get(next.task.copyId);
  draft=restore?.text||"";attachments=restore?.files||[];
  copyDrafts.delete(next.task.copyId);
 }
 state=next;
 if(keepReview){deskView=view;render();return}
 comparison=null;showDesk(view);
}

function interruptedTasks(){
 const rows=state.task.recovery.items;
 const kinds={task:t("任务","Task"),check:t("本地检查","Check"),team:t("协作","Team"),race:t("双方案","Comparison")};
 openPage("boardQueue",t("中断任务","Interrupted tasks"),rows.map(r=>line("boardInspect",r.title,
  [copyTitle(r.copy),kinds[r.kind],interruptionStage(r),stamp(r.at)].join(" · "),
  r.started?"history":"branch",false,r.id)).join(""));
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
 const filters=[...new Set(data.saves.map(s=>s.from))];
 openPage("boardSaves",t("存档记录","Saved versions"),`<div class="row">
 <select id="saveSource" aria-label="${t("来源副本","Source copy")}"><option value="">${t("全部副本","All copies")}</option>
 ${filters.map(k=>`<option value="${esc(k)}">${esc(copyTitle(k))}</option>`).join("")}</select>
 ${taskLive()||d.blocked?"":button("boardSave",t("存档","Save"),"savePoint","secondary")}</div>
 <div id="saveList"></div>`);
 const filter=()=>{
  const name=$("#saveSource").value;
  $("#saveList").innerHTML=data.saves.filter(s=>!name||s.from===name).map(s=>`<article class="save-item">
  <div><span class="save-dot"></span><b class="break">${esc(s.title)}</b></div>
  <small>${esc(copyTitle(s.from))} · ${esc(s.when)}</small>
  ${button("boardLoad",t("从这里新建副本","Branch from here"),"branch","micro",teamValue(s.id))}</article>`).join("")||
  `<p class="hint">${t("暂无存档","No saved versions")}</p>`;
 };
 $("#saveSource").onchange=filter;
 $("#saveList").saves=data.saves;
 filter();
}
function boardDialog(title,content){
 dialog.onscroll=null;dialog.dataset.dismiss="close";
 dialog.innerHTML=`<section class="comparison">
  <div class="between"><h2>${esc(title)}</h2>${square("close","close",t("关闭","Close"))}</div>
  ${content}<p class="hint bad break" hidden id="dangerMessage"></p></section>`;
 if(!dialog.open)dialog.showModal();
 dialog.scrollTop=0;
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
  case "boardHome":showDesk("board");return;
  case "boardActivity":showDesk("activity");return;
  case "boardFind":{
   const text=draft.trim().replace(/^"|"$/g,"");
   if(/^[a-z]:[\\/]/i.test(text)){draft="";await openProject(text);return}
   await send();return;
  }
  case "boardRefresh":await switchCopy("boardSwitch",{copyId:d.copyId,name:d.copy});return;
  case "boardSelect":{
   const row=(dialog.open?comparison?.rows:inventory?.copies)?.find(c=>c.id===value);
   if(!row)return;
   await switchCopy("boardSwitch",copyRef(row));return;
  }
  case "boardStop":return taskAction("taskStop",value);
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
   if(reopen)await openSaves();toast(t("已存档 ","Saved ")+copyTitle(d.copy),1800);return;
  }
  case "boardSaves":await openSaves();return;
  case "boardLoad":await newCopy($("#saveList").saves.find(s=>s.id===value));return;
  case "boardCheck":await update("boardCheck",{revision:state.revision});return;
  case "boardPick":selectMergeFile(source,value);return;
  case "boardMerge":await mergeReviewedFiles();return;
  case "boardUndo":
   if(draft.trim()||attachments.length)throw Error(t("请先处理合并副本中的草稿","Resolve the draft on this copy first."));
   await switchCopy("boardUndoMerge",{copyId:d.copyId});toast(t("已撤销合并，新副本已归档","Merge undone. Copy archived."));return;
  case "boardChecks":await checkComparison();return;
  case "boardReload":await drawComparison(comparison.tab);return;
  case "boardCompare":await compareCopies();return;
  case "boardTab":await drawComparison(value);return;
  case "boardPreview":
   boardDialog(t("页面预览","Page preview")+" · "+copyTitle(d.copy),`<div id="previewSingle"></div>${previewNote()}`);
   await watchPreview({name:d.copy,id:d.copyId},$("#previewSingle"));return;
 }
}
