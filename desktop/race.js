"use strict";
let raceTab="overview";
const optionName=i=>t("方案 ","Option ")+(i===0?"A":"B");
const letter=i=>`<span class="letter side${i}">${i===0?"A":"B"}</span>`;
const raceButtons=(action,text,ico,cls,side)=>button(action,text,ico,cls,`data-value="${side}"`);
function sameModel(a,b){
 return a===b||a!==null&&b!==null&&state.models[a].model===state.models[b].model&&state.models[a].base===state.models[b].base;
}

async function raceSetup(){
 if(reading){toast(t("正在读取附件","Reading attachments"));return}
 const ready=state.models.map((p,i)=>p.ready?i:null).filter(i=>i!==null);
 const choices=state.cli?[null,...ready]:ready;
 if(!state.online||!modelMode()||choices.length<2){
  const hint=!state.online?t("已锁定离线，可以体验临时项目中的双方案竞赛。","Offline only. Try the temporary comparison demo."):
   !modelMode()?t("请在运行方式中选择 OpenCode 或 Codex。","Choose OpenCode or Codex in Run mode."):
   t("请选择两个已配置的模型。安装了 Codex 时也可用 ChatGPT 登录作为其中一方。","Configure two models. Local Codex can also use ChatGPT for one side.");
  drawer("lab",t("多模型竞赛","Compare models"),`<p class="hint">${hint}</p>
    ${state.online&&(state.cli||state.opencode)?(!modelMode()?line("compass",t("运行方式","Run mode"),"","compass"):line("models",t("模型与 API","Models & API"),"","models")):""}
    ${line("raceDemo",t("体验离线竞赛","Try offline comparison"),t("不调用模型，不消耗额度","No model calls or credits"),"race")}`);
  return;
 }
 if(!state.task){
  const text=draft.trim();
  const hit=text?(await rpc("find",{text}))[0]:null;
  if(!hit?.best){
   await show("folder");
   toast(t("先选择项目，再点「双方案」","Choose a project, then click Compare"));return;
  }
  await openProject(hit.path);
  if(hit.nameOnly){draft="";render()}
 }
 const d=state.task;
 if(d.demo||d.blocked||!["Write","Results"].includes(d.page)){
  toast(t("请先回到可编辑的项目","Return to an editable project first"));return;
 }
 const first=choices.includes(state.selected)?state.selected:choices[0];
 const second=ready.find(i=>!sameModel(first,i))??null;
 const card=(i,selected)=>`<label class="config-side"><span class="row">${letter(i)}${optionName(i)}</span>
  <select id="model${i}">${choices.map(value=>`<option value="${value===null?"login":value}" ${value===selected?"selected":""}>${esc(value===null?t("ChatGPT 登录","ChatGPT login"):state.models[value].model+" · "+state.models[value].base)}</option>`).join("")}</select>
  <small id="target${i}" class="sub"></small></label>`;
 const include=d.chat.context?`<label class="row"><input id="raceContext" type="checkbox">${t("向双方附带最近 ","Share the last ")}${d.chat.context}${t(" 轮对话"," turns with both models")}</label>`:"";
 modal(t("多模型竞赛","Compare two models"),`<p class="sub pad">${esc(d.label)} · ${t("从副本 ","Start from copy ")}${esc(d.copy)}${t(" 的同一份存档并行运行"," and run two independent copies in parallel")}</p>
 <div class="config-grid">${card(0,first)}${card(1,second)}</div>
 <label class="field" for="racePrompt">${t("共同需求","Shared task")}</label>
 <textarea id="racePrompt" maxlength="8000" spellcheck="false" placeholder="${t("希望两个模型解决什么问题？","What should both models work on?")}"></textarea>
 ${attachments.length?`<div class="attachments">${chips(attachments.map(f=>f.name))}</div>`:""}${include}
 <p class="hint warn">${t("两边各启动 1 次任务，可能分别产生多次模型请求和费用。下一步核对发送范围。","Each model gets one agent turn. Both can make multiple requests and incur charges. Review what will be shared next.")}</p>`,
 "raceReview",t("核对两份任务","Review both turns"));
 const area=$("#racePrompt");area.value=draft;
 area.oninput=()=>{draft=area.value;const prompt=$("#prompt");if(prompt)prompt.value=draft};
 const sync=()=>{
  const [a,b]=raceModels();
  for(const [i,v] of [a,b].entries()){
   const p=state.models[v];
   $("#target"+i).textContent=p?wires[p.wire]+" · "+p.base:t("本机 Codex · OpenAI","Local Codex · OpenAI");
  }
  const same=sameModel(a,b);
  $('[data-act="raceReview"]').disabled=same;
  $("#dangerMessage").hidden=!same;
  $("#dangerMessage").textContent=t("请给 A 和 B 选择不同的模型或服务。","Choose different models or providers.");
 };
 $("#model0").onchange=$("#model1").onchange=sync;
 sync();area.focus({preventScroll:true});
}
function raceModels(){
 return [$("#model0").value,$("#model1").value].map(x=>x==="login"?null:Number(x));
}
function raceConsent(r,d){
 const action=r.demo?t("开始离线竞赛","Start offline demo"):t("允许两份任务并开始","Approve both turns");
 const models=r.cards.map((c,i)=>`<div class="config-side"><div class="row">${letter(i)}<b class="break">${esc(c.model)}</b></div>
 <div class="sub break">${t("副本 ","Copy ")}${esc(c.name)} · ${esc(r.demo?t("离线脚本","Offline script"):c.endpoint?c.wire+" · "+c.endpoint:t("OpenAI · 使用 ChatGPT 账号额度","OpenAI · ChatGPT allowance"))}</div></div>`).join("");
 const warning=r.demo?t("在临时项目中并行执行两段预设脚本，只检查源码文本。无需账号，不消耗额度。","Two scripted edits in a temporary project. Source text checks only. No model calls or credits."):
 t("两个模型将分别收到下方内容。每边 1 次任务，可能各自发出多次请求并单独计费。本机助手在 mOne 沙箱外管理工具，项目代码和命令输出可能发送给对应服务。","Both models receive the request below. One agent turn each may cause multiple billable requests. Each agent controls tools outside the mOne sandbox. Project code and command output may reach each provider.");
 modal(r.demo?t("双方案竞赛演示","Offline comparison"):t("允许两份任务联网？","Allow both turns online?"),
 `<dl><dt>${t("项目","Project")}</dt><dd>${esc(d.root)}</dd><dt>${t("共同起点","Start")}</dt><dd>${t("副本 ","Copy ")}${esc(d.copy)}${d.patch?t("，含当前待审查改动",", including pending changes"):""}</dd>
 ${r.demo?"":`<dt>Agent</dt><dd>${[...new Set(r.cards.map(c=>c.path))].map(esc).join("<br>")}</dd>`}
 <dt>${t("共同检查","Check")}</dt><dd>${esc(r.check)}</dd></dl>
 <div class="config-grid">${models}</div><p class="hint warn">${warning}</p>
 <strong>${r.demo?t("共同需求","Shared task"):t("双方收到的内容","Request to both")}</strong><pre>${esc(r.request)}</pre>`,
 "raceStart",action,"raceExit");
 reviewGate("raceStart",action);
}
function raceStats(patch){
 let files=0,added=0,removed=0,hunk=false;
 for(const line of patch.split("\n")){
  if(line.startsWith("diff --git ")){files++;hunk=false}
  else if(line.startsWith("@@ "))hunk=true;
  else if(hunk&&line[0]==="+")added++;
  else if(hunk&&line[0]==="-")removed++;
 }
 return `<div class="race-stats">${icon("file",15)}${files}${t(" 个文件",files===1?" file":" files")}<b>+${added}</b><b>−${removed}</b></div>`;
}
function cardHead(c,i,r){
 const via=r.demo?t("本地预设脚本","Local script"):c.endpoint||"OpenAI · ChatGPT";
 return `<div class="side-header">${letter(i)}<div class="side-model"><b class="ellipsis" title="${esc(c.model)}">${esc(r.demo?optionName(i):c.model)}</b><small class="ellipsis" title="${esc(via)}">${esc(via)}</small></div><span class="badge">${t("副本 ","Copy ")}${esc(c.name)}</span></div>`;
}
function verdict(row){
 const label=row.stopped?t("已停止","Stopped"):row.error?t("任务异常","Task error"):row.finding||t("未检查","Unchecked");
 return `<span class="verdict ${row.passed&&!row.error?"passed":"neutral"}">${row.passed&&!row.error?icon("check",15):""}${esc(label)}</span>`;
}
function resultSide(c,i,r){
 const row=r.rows[i];
 let body="";
 if(raceTab==="delta"){
  body=row.blocked?`<p class="hint warn">${t("无法读取完整差异","Diff unavailable")}</p>`:
   row.delta?diff(row.delta):`<p class="hint">${t("本轮没有新增文件改动。","No new edits this turn.")}</p>`;
 }else if(raceTab==="checks"){
  body=`<b class="sub">${esc(row.check||r.check)}</b><pre>${esc(row.log||t("没有检查日志","No check log"))}</pre>
   <div class="timeline">${steps(row.events,false)}</div>`;
 }else{
  body=`${row.summary?`<div class="answer">${markdown(row.summary)}</div>`:""}
   ${row.delta?`<details class="edits"><summary>${t("查看本轮改动","Show this turn’s changes")}</summary>${diff(row.delta)}</details>`:""}
   ${!row.delta&&!row.blocked&&!row.error?`<p class="hint warn">${t("本轮没有新增改动，检查结果仅反映原有文件。","No edits this turn. Checks reflect the starting files.")}</p>`:""}
   ${!row.summary&&!row.error?`<p class="sub">${t("没有文字回复","No text reply")}</p>`:""}`;
 }
 return `<article class="race-card">${cardHead(c,i,r)}
 <div class="side-metrics">${verdict(row)}<span>${duration(row.ms)}</span>${row.blocked?"":raceStats(row.delta)}</div>
 <div class="side-content">${row.error?`<p class="hint warn">${esc(row.error)}</p>`:""}${body}</div>
 <div class="pick-row">${row.selectable?raceButtons("racePick",t("选用方案 ","Choose ")+(i===0?"A":"B"),"next",row.passed?"primary":"secondary",i):`<span class="sub">${t("本次结果不可选用","This result cannot be selected")}</span>`}</div></article>`;
}
function raceResults(r){
 const label=r.identical===true?t("两个方案的文件改动相同","Both copies have identical changes"):t("仅展示相对共同存档的改动","Changes since the common save");
 const tabs=[["overview",t("结果概览","Summary")],["delta",t("本轮改动","Changes")],["checks",t("检查与步骤","Checks & steps")]];
 return `<div class="race-toolbar"><div class="race-tabs">${tabs.map(([id,name])=>button("raceTab",name,"",id===raceTab?"chosen":"",`aria-pressed="${id===raceTab}" data-value="${id}"`)).join("")}</div>
 ${r.rows.every(x=>!x.blocked)?button("raceDiff",t("对比 A → B","Diff A → B"),"diff","micro"):""}</div>
 <p class="sub tiny">${label}</p><div class="race-grid">${r.cards.map((c,i)=>resultSide(c,i,r)).join("")}</div>
 <p class="race-note">${icon("shield",16)}${t("选用后切换到该副本，其他副本仍保留。写回原项目需要单独确认。","Choosing switches copies and keeps the others. Applying changes requires separate approval.")}</p>`;
}
function liveRace(r){
 if(r.stage==="preparing"){
  $("#setupText").textContent=r.stopping?t("正在停止，不会启动模型","Stopping before model execution"):t("正在保存起点，创建并校验两份副本…","Saving the starting point and verifying both copies…");
  $('[data-act="raceStop"]').disabled=!!r.stopping;
 }else{
  r.rows.forEach((row,i)=>{
   const col=$("#live"+i),log=col.querySelector(".timeline");
   col.querySelector("time").textContent=duration(row.ms);
   const status=col.querySelector(".phase");
   if(row.running)status.textContent=row.stopping?t("正在停止…","Stopping…"):row.queued?t("排队中","Queued"):t("运行中","Running");
   else status.innerHTML=verdict(row);
   col.querySelector("button").disabled=!row.running||row.stopping;
   updateTimeline(log,row.events,row.running);
  });
 }
 clearTimeout(pollTimer);
 const current=state;
 pollTimer=setTimeout(async()=>{
  try{
   const next=await rpc("racePoll");
   if(current!==state)return;
   state.race=next;
   if(next.stage!==r.stage){render();return}
   liveRace(next);
  }catch(err){if(current===state){fail(err);state=await rpc("init");render()}}
 },300);
}
function renderRace(){
 const r=state.race,d=state.task;
 if(r.stage==="review"){raceConsent(r,d);return}
 const live=r.stage==="running"||r.stage==="preparing";
 const close=live?button("raceStop",t("全部停止","Stop both"),"stop","danger"):button("raceExit",t("返回原副本","Back to source"),"back","secondary");
 const start=t("起点 · 副本 ","Start · Copy ")+d.copy;
 const task=d.chat.pending?.prompt||"";
 const title=r.stage==="results"?t("结果对比","Compare results"):r.demo?t("双方案竞赛演示","Offline comparison"):t("多模型竞赛","Model comparison");
 let body="";
 if(r.stage==="preparing")body='<div class="setup-wait"><span class="spinner"></span><span id="setupText"></span></div>';
 if(r.stage==="failed")body=`<p class="hint warn">${esc(r.error)}</p>`;
 if(r.stage==="running")body=`<div class="race-grid">${r.cards.map((c,i)=>`<article id="live${i}" class="race-card">
  ${cardHead(c,i,r)}<div class="side-metrics"><b class="phase"></b><time></time></div>
  <div class="timeline" role="log"></div><div class="pick-row">${raceButtons("raceStop",t("停止 ","Stop ")+optionName(i),"stop","quiet",i)}</div></article>`).join("")}</div>`;
 if(r.stage==="results")body=raceResults(r);
 main.innerHTML=`<section class="arena"><div class="between"><h1>${title}</h1>${close}</div>
 <div class="race-meta"><b>${esc(start)}</b>${r.save?`<span title="${r.save}">${t("存档于 ","Saved ")}${esc(stamp(r.save))}</span>`:""}<span>${esc(r.check)}</span></div>
 <details class="shared"><summary><span class="ellipsis">${esc(task)}</span>${icon("down",15)}</summary><div class="break">${esc(task)}</div></details>
 <div id="arenaBody">${body}</div></section>`;
 main.scrollTop=0;
 if(live)liveRace(r);
}
async function raceAction(action,value){
 const revision=state.revision;
 if(!state.race){
  if(action==="raceSetup"){await raceSetup();return}
  if(action==="raceDemo"){
   raceTab="overview";
   await update("raceDemo",{revision});clearDraft();return;
  }
  if(action==="raceReview"){
   const prompt=$("#racePrompt").value.trim();
   if(!prompt){$("#racePrompt").focus();throw new Error(t("请输入共同需求","Enter a shared task"))}
   raceTab="overview";
   await update("raceReview",{prompt,models:raceModels(),files:attachments,context:!!$("#raceContext")?.checked,revision});
  }
  return;
 }
 if(action==="raceTab"){
  if(raceTab===value)return;
  raceTab=value;
  const current=$(".race-grid");
  const next=document.createElement("template");next.innerHTML=raceResults(state.race);
  current.replaceWith(next.content.querySelector(".race-grid"));
  for(const b of document.querySelectorAll(".race-tabs button")){
   b.classList.toggle("chosen",b.dataset.value===value);b.setAttribute("aria-pressed",String(b.dataset.value===value));
  }
  return;
 }
 if(action==="raceDiff"){
  const {patch}=await rpc("raceDiff",{revision});
  dialog.innerHTML=`<div class="between"><h2>${t("方案 A → 方案 B","Option A → Option B")}</h2>${square("close","close",t("关闭","Close"))}</div>
   <p class="sub pad">${t("减号代表 A 中的内容，加号代表 B 中的内容。","Minus shows content in A, plus shows content in B.")}</p>
   ${patch?diff(patch):`<p class="hint good">${t("两份副本内容相同。","Both copies have the same files.")}</p>`}`;
  dialog.dataset.dismiss="close";dialog.showModal();return;
 }
 if(action==="raceStart"){
  await update(action,{revision});clearDraft();return;
 }
 if(action==="raceStop"){
  await update(action,{revision,side:value===undefined?null:Number(value)});return;
 }
 if(action==="raceExit"){
  const r=state.race;
  if(!r.demo&&(r.stage==="failed"||r.rows?.every(x=>!x.selectable)))draft=state.task.chat.pending?.prompt||"";
  await update(action,{revision});return;
 }
 if(action==="racePick"){
  await update(action,{revision,side:Number(value)});
  const thread=$(".thread");if(thread)thread.scrollTop=thread.scrollHeight;
 }
}
