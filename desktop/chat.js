"use strict";
// Model text is untrusted. Render only this small set of formatting tokens.
// In particular, never create links, external images, raw HTML or command buttons.
function markdown(text){
 const parts=[], lines=text.replace(/\r\n?/g,"\n").split("\n");
 function inline(line){
  return line.split(/(`[^`\n]+`|\*\*[^*\n]+\*\*)/g).map((s,i)=>{
   if(i%2===0)return esc(s);
   return s[0]==="`"?`<code>${esc(s.slice(1,-1))}</code>`:`<strong>${esc(s.slice(2,-2))}</strong>`;
  }).join("");
 }
 let list="";
 function endList(){if(list)parts.push(`</${list}>`);list=""}
 for(let i=0;i<lines.length;i++){
  const line=lines[i], fence=/^\s*```(.*)$/.exec(line);
  const item=/^\s*(?:([-*+])|\d+[.)])\s+(.+)$/.exec(line);
  const next=item?(item[1]?"ul":"ol"):"";
  if(next!==list)endList();
  if(fence){
   const code=[];
   while(++i<lines.length&&!/^\s*```\s*$/.test(lines[i]))code.push(lines[i]);
   const lang=fence[1].trim().slice(0,32);
   parts.push(`<div class="snippet"><div class="between"><span class="ellipsis">${esc(lang||t("代码","Code"))}</span>${button("copyCode",t("复制代码","Copy code"),"copy","micro")}</div><pre><code>${esc(code.join("\n"))}</code></pre></div>`);
  }else if(item){
   if(!list){list=next;parts.push(`<${list}>`)}
   parts.push(`<li>${inline(item[2])}</li>`);
  }else if(/^#{1,6} +/.test(line)){
   parts.push(`<h4>${inline(line.replace(/^#{1,6} +/,""))}</h4>`);
  }else if(line.startsWith("> ")){
   parts.push(`<blockquote>${inline(line.slice(2))}</blockquote>`);
  }else if(line.trim())parts.push(`<div>${inline(line)}</div>`);
  else if(parts.length&&parts.at(-1)!=="<br>")parts.push("<br>");
 }
 endList();
 return parts.join("");
}

async function copyText(text){
 // NavigateToString runs on about:blank, without a secure Clipboard API.
 const old=document.activeElement, area=document.createElement("textarea");
 area.value=text;area.readOnly=true;area.style.cssText="position:fixed;left:-9999px;top:0";
 (dialog.open?dialog:document.body).append(area);
 try{
  area.select();
  if(!document.execCommand("copy"))throw new Error(t("请选中文字后按 Ctrl+C","Select text and press Ctrl+C"));
  toast(t("已复制","Copied"));
 }finally{area.remove();old?.focus({preventScroll:true})}
}

let attachments=[], reading=false;
function clearDraft(){draft="";attachments=[]}
function chips(files,editable=false){
 return files.map((name,i)=>`<span class="attachment">${editable?
  `<button data-act="previewFile" data-value="${i}" title="${esc(name)}">${icon("file",15)}<span class="ellipsis">${esc(name)}</span></button>${square("removeFile","close",t("移除","Remove")+" "+name,`data-value="${i}"`)}`:
  `${icon("file",15)}<span class="ellipsis">${esc(name)}</span>`}</span>`).join("");
}
function redrawFiles(){
 const box=$("#files");
 if(box)box.innerHTML=chips(attachments.map(f=>f.name),true);
}
async function addFiles(list){
 const input=$("#upload");
 if(!input||!list.length||reading||dialog.open||!panel.hidden)return;
 const batch=[...list];
 const bytes=attachments.reduce((n,f)=>n+new TextEncoder().encode(f.text).length,0);
 if(attachments.length+batch.length>5||batch.reduce((n,f)=>n+f.size,bytes)>32768){
  toast(t("最多 5 个 UTF-8 文本文件，合计不超过 32 KiB","Up to 5 UTF-8 text files, 32 KiB total"));return;
 }
 reading=true;
 try{
  const files=[];
  for(const f of batch){
   let text;
   try { text=new TextDecoder("utf-8",{fatal:true}).decode(await f.arrayBuffer()); }
   catch {throw new Error(t("无法读取 UTF-8 文本文件","Cannot read UTF-8 text file")+" · "+f.name)}
   if(!text||/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/.test(text))throw new Error(t("请使用非空文本文件","Choose non-empty text files")+" · "+f.name);
   files.push({name:f.name,text});
  }
  if(input!==$("#upload"))return;
  // The same validation runs again when preparing the exact review text.
  await rpc("checkFiles",{files:[...attachments,...files]});
  if(input!==$("#upload"))return;
  attachments.push(...files);redrawFiles();$("#prompt").focus();
 }catch(err){fail(err)}
 finally{reading=false}
}
function installDrop(){
 let depth=0;
 function clear(){depth=0;document.body.classList.remove("dropping")}
 document.addEventListener("dragenter",e=>{
  if(!e.dataTransfer.types.includes("Files"))return;
  e.preventDefault();depth++;
  if($("#upload")&&!dialog.open&&panel.hidden)document.body.classList.add("dropping");
 });
 document.addEventListener("dragover",e=>{
  if(!e.dataTransfer.types.includes("Files"))return;
  e.preventDefault();e.dataTransfer.dropEffect=$("#upload")?"copy":"none";
 });
 document.addEventListener("dragleave",()=>{if(--depth<=0)clear()});
 document.addEventListener("drop",e=>{
  clear();
  if(!e.dataTransfer.types.includes("Files"))return;
  e.preventDefault();addFiles(e.dataTransfer.files);
 });
 window.addEventListener("blur",clear);
}
function previewFile(index){
 const file=attachments[index];
 dialog.innerHTML=`<div class="between"><h2 class="break">${esc(file.name)}</h2>${square("close","close",t("关闭","Close"))}</div>
 <p class="hint">${t("仅在本机预览。确认联网后，本轮会发送文件名和以下全文。","Local preview. Approval sends this name and text for this turn.")}</p><pre>${esc(file.text)}</pre>`;
 dialog.dataset.dismiss="close";dialog.showModal();dialog.scrollTop=0;
}

function composer(compact){
 const d=state.task,local=state.mode==="inspect"||d?.demo,name=d?.demo?t("包邮规则演示","Shipping demo"):d?.label||t("选择项目","Choose project");
 const hint=t("添加文本文件，也可拖入 · 最多 5 个，合计 32 KiB","Add or drop up to 5 text files, 32 KiB total");
 return `<div class="composer ${compact?"compact":""}" data-drop="${t("松开以添加文本文件","Drop text files here")}">
 <div class="attachments" id="files"></div>
 <textarea id="prompt" rows="${compact?1:2}" aria-label="${t("需求","Task")}" spellcheck="false" maxlength="8000" ${local&&d?"readonly":""} placeholder="${esc(local?t("搜索项目…","Find project…"):compact?t("继续对话…","Follow up…"):t("输入任务…","Describe task…"))}"></textarea>
 <div class="bar">
 ${local?"":`<input type="file" multiple hidden id="upload" aria-label="${hint}">${square("attach","attach",hint)}`}
 <button class="tool project ${d?"linked":""}" data-act="folder" title="${esc(d?.root||name)}">${icon("folder",17)}<span class="ellipsis" id="projectLabel">${esc(name)}</span>${icon("down",13)}</button>
 <button class="tool" data-act="${local||state.mode==="isolated"?"compass":"models"}" ${d?.demo?"disabled":""}>${icon("models",17)}<span class="ellipsis">${esc(label())}</span>${icon("down",13)}</button>
 ${d&&!d.demo&&state.online?`<button class="mention" data-act="teamAssign" title="${t("单独指派","Assign task")}" aria-label="${t("单独指派","Assign task")}">@</button>`:""}
 ${d?.demo?"":`<button class="race-entry" data-act="raceSetup" title="${t("多模型竞赛","Compare two models")}" aria-label="${t("多模型竞赛","Compare two models")}">${icon("race",17)}<span>${t("双方案","Compare")}</span></button>
 <button class="race-entry" data-act="teamHub" title="${t("团队协作与记忆","Team & memory")}" aria-label="${t("团队协作与记忆","Team & memory")}">${icon("team",17)}<span>${t("协作","Team")}</span></button>`}
 <button class="send" data-act="send" aria-label="${t("下一步","Continue")}" title="${local?t("开始本地检查","Check copy"):t("核对任务","Review task")}">${icon("up",23)}</button>
 </div></div>`;
}
function bindComposer(){
 const area=$("#prompt"),d=state.task;
 if(!area)return;
 area.value=d?.demo?(d.patch?t("补充零元订单测试。","Add a test for an empty order."):t("检查满 50 元是否包邮。","Check free shipping at 50.")):area.readOnly?t("检查当前副本。","Run local checks."):draft;
 area.oninput=()=>{draft=area.value;resize();suggest()};
 area.onkeydown=e=>{if(e.key==="Enter"&&!e.shiftKey&&!e.isComposing&&e.keyCode!==229){e.preventDefault();$("#main .send").click()}};
 const autosize=CSS.supports("field-sizing","content");
 function resize(){
  if(autosize)return;
  area.style.height="auto";area.style.height=area.scrollHeight+"px"
 }
 resize();suggest();
 if(!area.readOnly)area.focus({preventScroll:true});
 const upload=$("#upload");
 if(upload){
  redrawFiles();
  upload.onchange=()=>{addFiles(upload.files);upload.value=""};
 }
}

function stamp(at){
 return new Date(at).toLocaleString(t("zh-CN","en"),{month:"short",day:"numeric",hour:"2-digit",minute:"2-digit",hour12:false});
}
function duration(ms){
 if(ms<10000)return (ms/1000).toFixed(1)+t(" 秒","s");
 const s=Math.floor(ms/1000);
 return s<60?s+t(" 秒","s"):Math.floor(s/60)+":"+String(s%60).padStart(2,"0");
}
function historyPanel(){
 const d=state.task;
 if(!d){
  drawer("history",t("历史会话","Conversations"),`<p class="hint">${t("选择项目，查看它的本机会话。","Choose a project to see its local conversations.")}</p>${state.projects.map(p=>line("open",p.label,p.path,"folder",false,p.path)).join("")}${line("folder",t("选择其他项目","Other projects"),"","plus")}`);
  return;
 }
 const c=d.chat;
 drawer("history",t("历史会话","Conversations"),`${crumb(d)}
 ${button("newChat",t("新建会话","New conversation"),"plus","primary full")}
 <p class="sub tiny pad">${d.demo?t("演示会话仅在当前临时项目中可见。","Demo conversations are temporary."):c.temporary?t("无法保存会话，当前更改仅本次打开有效。","Storage unavailable. Changes last only until you close this project."):t("当前 Windows 账户加密保存，最多 20 个会话。切换会话会保留当前副本。","Protected by your Windows account. Switching conversations keeps the current copy.")}</p>
 <input id="chatSearch" placeholder="${t("搜索会话标题","Search titles")}"><div id="chatList" class="list pad"></div>`,true);
 const filter=()=>{
  const q=$("#chatSearch").value.trim().toLowerCase();
  $("#chatList").innerHTML=c.sessions.map((s,i)=>!s.title.toLowerCase().includes(q)?"":`<div class="pair">${line("selectChat",s.title,s.copy+" · "+stamp(s.at)+" · "+s.count+t(" 轮"," turns"),"chat",c.selected===i,i)}${square("deleteChat","trash",t("删除会话","Delete conversation"),`data-value="${i}"`)}</div>`).join("")||`<p class="hint">${t("没有匹配的会话","No conversations found")}</p>`;
 };
 $("#chatSearch").oninput=filter;filter();
}

function steps(events,live){
 return events.map(([ms,x],i)=>`<div class="row">${live&&i===events.length-1?'<span class="spinner"></span>':'<i></i>'}${esc(x)}<time>${(ms/1000).toFixed(1)} s</time></div>`).join("");
}
// Update only the previous activity and new rows, keeping the operator's
// position when reading an older part of the log.
function updateTimeline(log,events,live){
 const last=log.previousEvents||[];
 let common=0;
 while(common<events.length&&common<last.length&&last[common][0]===events[common][0]&&last[common][1]===events[common][1])common++;
 if(common===events.length&&common===last.length&&live===log.wasLive)return false;
 const follow=log.scrollHeight-log.scrollTop-log.clientHeight<24;
 if(log.wasLive&&common===last.length)common=Math.max(0,common-1);
 while(log.children.length>common)log.lastElementChild.remove();
 log.insertAdjacentHTML("beforeend",steps(events.slice(common),live));
 log.previousEvents=events;log.wasLive=live;
 if(follow)log.scrollTop=log.scrollHeight;
 return true;
}
function message(turn,i){
 const status={
  failed:t("本轮未完成","Turn failed"),stopped:t("本轮已停止","Turn stopped"),
  private:t("回复疑似含有密钥，已从历史记录中省略。","Possible secret. Reply omitted from history."),
  ok:t("助手没有返回文字。","No text returned.")
 };
 const live=turn.status==="running";
 return `<article class="turn">
 <div class="question"><div class="break">${esc(turn.prompt)}</div>${turn.files.length?`<div class="attachments">${chips(turn.files)}</div>`:""}</div>
 <div class="byline">${icon(turn.team?.length?"team":"chat",17)}<b class="ellipsis">${esc(turn.agent)}</b><span>${t("副本","Copy")} ${esc(turn.copy)}</span><time>${stamp(turn.at)}</time></div>
 ${turn.team?.length?`<div class="team-flow" ${live?'id="liveTeam"':""}>${teamSteps(turn,turn.steps)}</div>`:""}
 ${roomFeed(turn,live)}
 ${live?`<div class="live ${state.room?"team-live":""}"><div class="between"><strong id="activity"></strong><time id="elapsed"></time></div><div id="progress" class="timeline" role="log"></div></div>`:
 `<details class="trace"><summary>${turn.steps.length}${t(" 个步骤"," steps")} · ${duration(turn.ms)}</summary><div class="timeline">${steps(turn.steps,false)}</div></details>
 ${turn.messages?.length&&turn.answer?`<details class="trace"><summary>${t("本轮汇总","Run summary")}</summary><div class="answer">${markdown(turn.answer)}</div></details>`:`<div class="answer">${turn.answer?markdown(turn.answer):esc(status[turn.status])}</div>`}
 <div class="message-tools">${turn.answer?button("copyReply",t("复制回复","Copy reply"),"copy","micro",`data-value="${i}"`):""}
 ${turn.online?button("reuse",t("重新编辑","Edit prompt"),"edit","micro",`data-value="${i}"`):""}
 ${turn.answer&&!state.task.demo?button("teamRemember",t("存为记忆","Save note"),"book","micro",`data-value="${i}"`)+button("teamLearn",t("存为技能","Save skill"),"code","micro",`data-value="${i}"`):""}</div>`}
 </article>`;
}

function fileReview(d){
 if(d.page==="Applied")return `<div class="hint good">${t("已写回项目，副本和存档已保留。","Applied to project. Copies and saves are kept.")}</div>
 <div class="actions">${button("new",t("返回首页","Home"),"home")}${d.demo?"":button("refine",t("继续工作","Continue"),"next","primary")}</div>`;
 const patch=d.patch&&!d.blocked;
 const count=patch?(d.patch.match(/^diff --git /gm)||[]).length:0;
 return `${d.notice?`<p class="hint break">${esc(d.notice)}</p>`:""}
 ${d.error?`<p class="hint bad break">${esc(d.error)}</p>`:""}
 ${d.check?`<details class="group"><summary>${esc(d.finding)}${d.finding===d.check?"":" · "+esc(d.check)}</summary><pre>${esc(d.log)}</pre></details>`:""}
 ${patch?`<details class="group edits"><summary>${t("当前副本的改动","Current copy changes")}${count?" · "+count+t(" 个文件"," files"):""}</summary>${diff(d.patch)}</details>`:d.page==="Results"?`<p class="sub">${d.blocked?t("无法读取完整差异","Diff unavailable"):t("副本中没有待写回的文件改动。","No file changes to apply.")}</p>`:""}
 ${d.page==="Results"&&(d.canRestore||patch)?`<div class="actions">
 ${d.canRestore?button("restore",t("恢复存档","Restore"),"undo","quiet"):""}
 ${patch?button("apply",t("写回项目","Apply changes"),"check","primary"):""}</div>`:""}`;
}
function conversation(){
 const d=state.task,c=d.chat,live=d.page==="Running",local=d.demo||state.mode==="inspect";
 const editable=d.page==="Write"||d.page==="Results"&&d.canRefine;
 const context=!local&&c.context?`<label class="row"><input id="context" type="checkbox" ${c.include?"checked":""}>${t("附带最近 ","Include last ")}${c.context}${t(" 轮对话"," turns")}</label>`:"";
 main.innerHTML=`<section class="thread"><div class="messages">
 <div class="thread-head between">${d.demo?crumb(d):button("boardHome",t("工作台","Workbench")+" · "+d.copy,"back","quiet")}${button("history",t("历史会话","Conversations"),"history","micro")}</div>
 ${c.turns.map(message).join("")}
 ${live?message(c.pending):fileReview(d)}
 ${c.temporary?`<p class="hint warn">${t("无法保存会话，当前更改仅本次打开有效。","Cannot save conversations. Changes are temporary.")}</p>`:""}
 </div></section>
 <div class="dock">${live?state.room?roomDock():`<div class="between"><span class="sub">${t("正在副本中工作","Working in the copy")}</span>${button("stop",t("停止任务","Stop task"),"stop","danger")}</div>`:editable?context+composer(true):""}</div>`;
 if(live)running();else bindComposer();
 const thread=$(".thread"), latest=thread.querySelector(".turn:last-of-type");
 const anchor=latest?.querySelector(".question").offsetHeight>thread.clientHeight/3?latest.querySelector(".byline"):latest;
 thread.scrollTop=live||latest?.querySelector(".room-feed")||!anchor||d.page==="Applied"?thread.scrollHeight:
  Math.max(0,anchor.getBoundingClientRect().top-thread.getBoundingClientRect().top+thread.scrollTop-16);
}
function running(){
 const d=state.task, progress=$("#progress");
 if(!progress){conversation();return}
 const thread=$(".thread"), nearEnd=!!thread&&thread.scrollHeight-thread.scrollTop-thread.clientHeight<24;
 const changed=updateTimeline(progress,d.events,true);
 const changedRoom=syncRoom();
 if(changed||changedRoom){
  updateTeamSteps(d.chat.pending,d.events);
  if(onBoard()&&boardItem())redrawRow(boardItem());
  if(nearEnd)thread.scrollTop=thread.scrollHeight;
 }
 if(!state.room)$("#activity").textContent=d.stopping?t("正在停止…","Stopping…"):d.queued?t("排队中","Queued"):onBoard()&&d.events.length?d.events.at(-1)[1]:t("执行进度","Live progress");
 $("#elapsed").textContent=duration(d.elapsed);
 $('[data-act="stop"]').disabled=!!d.stopping;
 clearTimeout(pollTimer);
 pollTimer=setTimeout(async()=>{
  try{
   const response=await rpc("poll",{offset:state.room?.messages.length||0});
   if(d!==state.task||!progress.isConnected)return;
   if(response.progress){
    if(response.room){
     const r=response.room;
     r.messages=[...(state.room?.messages.slice(0,r.offset)||[]),...r.messages];
     state.room=r;
    }
    const statusChanged=d.queued!==response.queued||d.stopping!==response.stopping;
    d.events=response.progress;d.elapsed=response.elapsed;d.stopping=response.stopping;d.queued=response.queued;
    if(statusChanged&&onBoard()&&boardItem())redrawRow(boardItem());
    running();
   }else{
    if($("#roomNote")&&dialog.open){$("#dangerMessage").textContent=t("本轮已结束，消息未发送。","This run ended. Note not sent.");$("#dangerMessage").hidden=false;dialog.querySelector("[data-act=roomPost]").disabled=true}
    const scroll=thread?.scrollTop||0,follow=!thread||thread.scrollHeight-scroll-thread.clientHeight<32;
    state=response;render();if(!follow&&$(".thread"))$(".thread").scrollTop=scroll;
   }
  }catch(err){if(d===state.task&&progress.isConnected)fail(err)}
 },250);
}

async function send(){
 if(reading){toast(t("正在读取附件","Reading attachments"));return}
 const text=draft.trim();
 if(!state.task){
   const found=text?await rpc("find",{text}):[];
   const hit=text?(found[0]?.best?found[0]:null):state.projects[0];
   if(!hit){await show("folder");return}
   if(hit.nameOnly)draft="";
   await openProject(hit.path);return;
 }
 if(text.startsWith("@")&&!state.task.demo&&state.online){
  library=await rpc("teamInfo");
  const targets=agentChoices("build").filter(([,label])=>text==="@"+label.split(" · ")[0]||text.startsWith("@"+label.split(" · ")[0]+" "));
  if(targets.length===1){
   const [key,name]=targets[0];
   teamSetup(false,true,key,text.slice(name.split(" · ")[0].length+1).trim());return;
  }
  if(targets.length>1||text==="@"){teamSetup(false,true);return}
 }
 const local=state.task.demo||state.mode==="inspect";
 if(!local&&!text){$("#prompt")?.focus();toast(t("请先输入需求","Describe your task first"));return}
 if(!local&&state.mode==="opencode"&&!current()){editModel();return}
 if(!local&&modelMode()&&current()&&!current().ready){editModel(state.selected);return}
 const context=$("#context")?.checked||false;
 if(!$("#prompt"))return;
 state=await rpc("review",{prompt:local?"":text,context,files:local?[]:attachments});
 if(state.task.page==="Running")clearDraft();
 render();
}

// A conversation deletion and a profile deletion have independent selections.
let deletingChat;
async function selectConversation(next) {
 deskView = "activity";
 await update("chat",{index:next,revision:state.revision});
 clearDraft();
 render();
}
const chatActions = {
 attach: () => $("#upload").click(),
 removeFile(value) { attachments.splice(Number(value),1); redrawFiles(); },
 previewFile: value => previewFile(Number(value)),
 copyCode: (_, source) => copyText(source.closest(".snippet").querySelector("code").textContent),
 copyReply: value => copyText(state.task.chat.turns[value].answer),
 reuse(value) {
   const area=$("#prompt");
   if(!area||area.readOnly){toast(t("请切换到模型模式并打开输入框","Open a model conversation first"));return}
   area.value=state.task.chat.turns[value].prompt;area.oninput();area.focus();
 },
 newChat: () => selectConversation(null),
 selectChat(value) {
  if (Number(value) === state.task.chat.selected) return showDesk("activity");
  return selectConversation(Number(value));
 },
 deleteChat(value) {
   deletingChat=Number(value);
   modal(t("删除此会话？","Delete conversation?"),`<p class="hint break">${esc(state.task.chat.sessions[deletingChat].title)}</p><p class="sub">${t("删除后无法恢复。项目文件、副本和存档会保留。","This cannot be undone. Files, copies and saves will be kept.")}</p>`,"confirmDeleteChat",t("删除会话","Delete conversation"));
 },
 async confirmDeleteChat() {
  const active = state.task.chat.selected === deletingChat;
  await update("deleteChat",{index:deletingChat,revision:state.revision});
  if (active) { clearDraft(); render(); }
  await show("history");
 }
};
