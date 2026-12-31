"use strict";

// The task list is a live view of the same copy ids as the workbench.
// Never key a command by its visible position or retain a prompt in a notification.
let taskTick,taskTimer,taskScope="all";
const recentRuns=new Map();
function taskText(){
 return {
  all:t("全部","All"),running:t("运行中","Running"),queued:t("排队中","Queued"),
  review:t("待审查","Review"),complete:t("已完成","Done"),stopped:t("已停止","Stopped"),
  failed:t("需检查","Needs attention"),paused:t("已暂停","Paused"),stopping:t("停止中","Stopping")
 };
}
function liveCopy(id){
 const d=state.task;
 if(!d)return;
 if(id===d.copyId){
  if(taskLive())return {id,name:d.copy,elapsed:d.elapsed,stopping:d.stopping,queued:d.queued,queuePosition:d.queuePosition,
   last:d.chat.pending,room:state.room,step:d.events.at(-1)?.[1]};
  return;
 }
 return inventory?.workers.find(w=>w.id===id);
}
function taskData(){
 const d=state.task;
 if(!d||!inventory)return [];
 const result=[];
 for(const c of inventory.copies){
  const worker=liveCopy(c.id),room=worker?.room,active=room?.members[room.current];
  const last=worker?.last||c.lastCheck||c.last,here=c.id===d.copyId;
  let status;
  if(worker){
   recentRuns.delete(c.id);
   status=worker.stopping?"stopping":worker.queued?"queued":active?.paused?"paused":"running";
  }else{
   const ended=recentRuns.get(c.id);
   if(c.applied||here&&d.page==="Applied")status="complete";
   else if(c.problem||here&&d.blocked)status="failed";
   else if(ended==="stopped"||!ended&&last?.status==="stopped")status="stopped";
   else if(ended==="failed"||!ended&&last?.status==="failed"||here&&d.error)status="failed";
   else if(c.stats?.changed||!c.stats&&ended==="review")status="review";
   else if(ended||last)status="complete";
   else continue;
  }
  const group=worker?(status==="queued"?"queued":"running"):status==="review"?"review":"finished";
  const agent=active?.name||(last?lastAgent(last):status==="review"?t("未分配","Unassigned"):t("本地检查","Local checks"));
  const title=last?.title||last?.prompt||(!last&&status==="review"?t("文件改动","File changes"):t("本地检查","Local checks"));
  const step=status==="queued"?"":room?.checking?t("本地检查","Local checks"):active?.role||worker?.step||"";
  result.push({c,worker,status,group,agent,title,step,at:last?.at});
 }
 return result;
}
function taskCenter(){
 const interrupted=state.task?.recovery?.items.length||0;
 openPage("tasks",t("任务","Tasks"),`
  <div class="task-filters" role="group" aria-label="${t("筛选任务","Filter tasks")}">
   ${["all","running","queued","review"].map(key=>`<button data-act="taskFilter" data-value="${key}">${taskText()[key]}<span></span></button>`).join("")}
  </div>
  ${interrupted?button("boardQueue",t("中断任务","Interrupted tasks")+" · "+interrupted,"history","quiet"):""}
  <div id="taskList"></div>
  <div id="taskEmpty" class="empty-index" hidden>${icon("tasks",32)}<span></span>
    ${button("home",t("返回工作台","Back to studio"),"back","secondary")}</div>`,
  state.task?`<span class="task-project ellipsis" title="${esc(state.task.root)}">${icon("project",16)}${esc(state.task.label)}</span>`:"");
 refreshTasks();
}
function updateTaskRow(row,{c,worker,status,group,agent,title,step,at},labels){
 const id=teamValue(esc(c.id)),live=!!worker,stopping=status==="stopping";
 const name=copyTitle(c.name),when=status==="queued"?t("队列第 ","Queue #")+worker.queuePosition+t(" 位",""):live?duration(worker.elapsed):at?stamp(at):"";
 const change=c.stats?.changed&&!live?changeCount(c.stats):"";
 const signature=JSON.stringify([name,status,title,agent,step,change]);
 if(row.signature!==signature){
  const focus=row.contains(document.activeElement)?document.activeElement.dataset.act:null;
  row.signature=signature;
  row.dataset.key=c.id;row.dataset.status=status;
  row.innerHTML=`<button data-act="taskView" class="task-link" ${id} title="${esc(title)}">
   <span class="task-phase"><i></i>${labels[status]}</span>
   <span class="task-description"><strong class="ellipsis">${esc(title)}</strong>
    <span><b class="ellipsis">${esc(name)}</b><span class="ellipsis">${esc(agent)}</span>
     ${step?`<span class="ellipsis">${esc(step)}</span>`:""}</span></span>
   <span class="task-extra">${change?`<span class="copy-metrics">${change}</span>`:""}<time></time></span>
  </button><div class="task-options">
   ${live&&!stopping?button("taskAdd",t("追加要求","Add note"),"plus","quiet",id):""}
   ${live?square("taskStop","stop",(status==="queued"?t("取消排队","Cancel queued task"):t("停止","Stop"))+" "+name,id+(stopping?" disabled":"")):
     button("taskView",group==="review"?t("查看改动","Changes"):t("查看详情","Details"),"right","quiet",id)}
  </div>`;
  if(focus)(row.querySelector(`[data-act="${focus}"]:enabled`)||row.firstElementChild).focus({preventScroll:true});
 }
 const clock=row.querySelector("time");
 if(clock.textContent!==when)clock.textContent=when;
}
function refreshTasks(){
 const nav=$("#rail [data-act=tasks]");
 if(!nav)return;
 const rows=taskData(),counts={all:rows.length,running:0,queued:0,review:0,finished:0},labels=taskText();
 for(const row of rows)counts[row.group]++;
 const summary=nav.querySelector(".task-summary");
 const keys=["running","queued","review"].filter(k=>counts[k]);
 const title=[t("任务","Tasks"),...keys.map(k=>labels[k]+" "+counts[k])].join(" · ");
 if(nav.title!==title||!summary.dataset.ready){
  nav.title=title;nav.setAttribute("aria-label",title);summary.dataset.ready="1";
  summary.innerHTML=keys.map(k=>`<span class="${k}"><i></i><small>${labels[k]}</small><b>${counts[k]}</b></span>`).join("");
  alignNavLine();
 }
 if(section!=="tasks")return;
 for(const b of panel.querySelectorAll(".task-filters button")){
  b.setAttribute("aria-pressed",String(taskScope===b.dataset.value));
  b.querySelector("span").textContent=counts[b.dataset.value];
 }
 const list=$("#taskList"),existing=new Map([...list.children].map(el=>[el.dataset.key,el]));
 const order=["running","queued","review","finished"];
 const visible=rows.filter(item=>taskScope==="all"||taskScope===item.group);
 visible.sort((a,b)=>order.indexOf(a.group)-order.indexOf(b.group)||
  (a.group==="queued"?a.worker.queuePosition-b.worker.queuePosition:0));
 visible.forEach((item,i)=>{
  const row=existing.get(item.c.id)||document.createElement("article");
  existing.delete(item.c.id);
  updateTaskRow(row,item,labels);
  if(list.children[i]!==row)list.insertBefore(row,list.children[i]||null);
 });
 for(const row of existing.values())row.remove();
 const empty=$("#taskEmpty");
 empty.hidden=!!visible.length||taskScope==="all"&&!!state.task?.recovery?.items.length;
 if(!visible.length)empty.querySelector("span").textContent=!state.task?t("打开项目后可查看任务","Open a project to see tasks"):taskScope==="all"?t("暂无任务","No tasks yet"):t("没有符合条件的任务","No matching tasks");
}
// Browsing a conversation and typing a note do not freeze other copies.
// Pending approvals retain their exact reviewed state until the user decides.
function holdTaskTick(){
 return dialog.open&&!dialog.querySelector(".archive-preview,#nextNote,#roomNote,#findCommand,#compareBody,#previewSingle");
}
function scheduleTasks(){
 clearTimeout(taskTimer);
 if(!state?.task||state.race||state.team||!(taskLive()||state.background))return;
 taskTimer=setTimeout(()=>{
  if(busy||holdTaskTick()||taskTick){scheduleTasks();return}
  taskTick=advanceTasks().catch(fail).finally(()=>{taskTick=null;scheduleTasks()});
 },taskLive()?300:600);
}
async function advanceTasks(){
 const d=state.task,revision=state.revision;
 const reply=await boardRpc("boardTick",{offset:state.room?.messages.length||0});
 if(state.task!==d)return;
 if(inventory)inventory.workers=reply.workers;
 if(reply.state){
  const focusEnded=reply.done.some(x=>x.id===d.copyId);
  for(const item of reply.done){
   recentRuns.set(item.id,item.status);
   const copy=inventory?.copies.find(c=>c.id===item.id);
   if(copy)copy.stats=undefined;
  }
  const thread=$(".thread"),scroll=thread?.scrollTop||0,follow=!thread||thread.scrollHeight-scroll-thread.clientHeight<32;
  state=reply.state;
  // A different copy finishing increments the workspace revision. Rebind only
  // a still-paused step in the same copy and round, never a new assignment.
  const note=dialog.open&&$("#roomNote")?.dataset;
  if(note&&Number(note.revision)===revision){
   const room=liveCopy(note.copyId)?.room;
   const slot=room?.members[note.slot];
   if(room?.round===Number(note.round)&&slot?.pending&&slot.paused)note.revision=state.revision;
  }
  if(focusEnded){
   render();
   if(!follow&&$(".thread"))$(".thread").scrollTop=scroll;
  }else{
   if(taskLive())running();
   void loadCopies(state.task,false).catch(fail);
  }
  if(section==="history"){
   const focused=document.activeElement===$("#chatSearch"),cursor=$("#chatSearch")?.selectionStart;
   rememberPage();historyPanel();
   if(focused)$("#chatSearch")?.setSelectionRange(cursor,cursor);
  }
  if(section==="teamManage")void teamHub(currentTab());
  syncTaskAccess();
  const labels=taskText();
  toast(reply.done.map(x=>copyTitle(x.name)+" · "+labels[x.status]).join(" / "));
  if(!state.prefs?.silent)notifyCompletion(reply.done);
 }else if(reply.current){
  const tick=reply.current;
  if(tick.room){
   const r=tick.room;
   r.messages=[...(state.room?.messages.slice(0,r.offset)||[]),...r.messages];
   state.room=r;
  }
  const flags=d.queued!==tick.queued||d.stopping!==tick.stopping;
  d.events=tick.progress;d.elapsed=tick.elapsed;d.stopping=tick.stopping;d.queued=tick.queued;d.queuePosition=tick.queuePosition;
  if(flags&&boardItem())redrawRow(boardItem());
  running();
 }
 if(inventory&&reply.workers.length){
  const byId=new Map(inventory.copies.map(c=>[c.id,c]));
  for(const w of reply.workers)if(byId.has(w.id))redrawRow(byId.get(w.id));
 }
 refreshTasks();
 if(dialog.open&&$("#compareBody")&&comparison?.checking)await finishComparisonChecks();
}

const idleActions=new Set(["mode","lang","favorite","add","select","edit","teamPair","teamRoles","teamRemove",
 "teamRevoke","teamAdapters","teamNewNote","teamNewShared","teamImport","teamSkill","teamNote","teamAttach"]);
function syncTaskAccess(){
 const live=taskLive(),active=live||state.background>0;
 for(const b of panel.querySelectorAll("button[data-act]")){
  const a=b.dataset.act;
  const locked=live&&idleActions.has(a)||active&&(
   a==="browse"||a==="pathOpen"||a==="open"&&b.dataset.value!==state.task?.root);
  if(locked&&!b.disabled){
   b.dataset.taskLock=b.title;b.disabled=true;
   b.title=t("任务结束后可用","Available when tasks finish");
  }else if(!locked&&b.hasAttribute("data-task-lock")){
   b.title=b.dataset.taskLock;delete b.dataset.taskLock;b.disabled=false;
  }
 }
}
function taskControls(){
 return `<div class="actions task-controls">
  ${button("taskAdd",t("追加要求","Add note"),"plus","quiet",teamValue(esc(state.task.copyId)))}
  ${button("stop",t("停止任务","Stop task"),"stop","danger")}</div>`;
}
function draftNote(id){
 const copy=inventory.copies.find(c=>c.id===id);
 if(!copy)return;
 modal(copyTitle(copy.name)+" · "+t("下一轮草稿","Follow-up draft"),
  `<textarea id="nextNote" class="team-text" maxlength="8000" aria-label="${t("追加要求","Add instructions")}"></textarea>
  <p class="sub">${t("当前步骤已开始。补充内容将追加到这个副本的草稿，确认前不会发送。","This step has started. Save a draft for this copy and review it before sending.")}</p>`,
  "taskSaveDraft",t("保存草稿","Save draft"));
 $("#nextNote").dataset.copy=id;
 $("#nextNote").focus();
}
function taskAdd(id){
 const job=liveCopy(id);
 if(!job||job.stopping)return;
 const slots=(job.room?.members||[]).flatMap((member,i)=>member.pending?[[member,i]]:[]);
 if(!slots.length)return draftNote(id);
 if(slots.length===1)return roomAction("roomWrite",slots[0][1],id);
 modal(copyTitle(job.name)+" · "+t("追加要求","Add instructions"),`<div id="noteSlots" data-copy="${esc(id)}">
  ${slots.map(([member,i])=>line("taskSlot",member.name,member.role,"teamManage",false,i)).join("")}</div>`,
  "close",t("取消","Cancel"));
 dialog.querySelector(".actions").hidden=true;
}
function saveFollowUp(){
 const input=$("#nextNote"),id=input.dataset.copy,extra=input.value.trim();
 if(!extra){input.focus();return}
 const focused=state.task.copyId===id;
 const pending=copyDrafts.get(id)||{text:"",files:[]};
 const text=[focused?draft:pending.text,extra].filter(Boolean).join("\n");
 if(text.length>8000)throw Error(t("合并后超出 8000 字，请缩短补充内容","Combined draft exceeds 8,000 characters"));
 if(focused){
  draft=text;
  const field=main.querySelector("#prompt:not([readonly])");
  if(field){field.value=text;field.dispatchEvent(new Event("input"))}
 }
 else copyDrafts.set(id,{...pending,text});
 dialog.close();
 toast(t("已追加到下一轮草稿","Saved to follow-up draft"));
}
async function taskAction(action,value){
 switch(action){
  case "tasks":if(section!=="tasks")taskCenter();return;
  case "taskFilter":
   if(taskScope!==value){taskScope=value;refreshTasks();moveIntoPlace($("#taskList"),0,3,.8)}return;
  case "taskView":{
   const item=taskData().find(x=>x.c.id===value);
   if(!item)return;
   const next=item.worker?"activity":"board";
   if(value===state.task.copyId)showDesk(next);
   else adoptCopy(await boardRpc("boardSwitch",copyRef(item.c)),next);
   return;
  }
  case "taskStop":{
   const job=liveCopy(value);
   if(!job||job.stopping)return;
   const current=value===state.task.copyId;
   await boardRpc(current?"stop":"boardStop",{copyId:value});
   if(current){state.task.stopping=true;running()}else job.stopping=true;
   refreshTasks();return;
  }
  case "taskAdd":return taskAdd(value);
  case "taskSlot":{
   const id=$("#noteSlots").dataset.copy;
   dialog.close();return roomAction("roomWrite",value,id);
  }
  case "taskSaveDraft":saveFollowUp();return;
 }
}
