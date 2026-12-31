"use strict";

// Keep the reviewed selection bound to the pair and exact contents.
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
 comparison={rows,next:data.next};
 const b=rows.find(c=>c.id!==a.id&&c.base===a.base);
 const choose=(c,index)=>`<select id="side${index}" aria-label="${index===0?t("左侧副本","Left copy"):t("右侧副本","Right copy")}">
  ${rows.map(r=>`<option value="${esc(r.id)}" ${r.id===c.id?"selected":""}>${esc(copyTitle(r.name))}</option>`).join("")}</select>`;
 boardDialog(t("成果验收","Review copies"),`<div class="compare-head"><div class="row">${choose(a,0)}${icon("next",14)}${choose(b,1)}</div>
 <div class="compare-tabs">${[["both",t("各自改动","Changes")],["delta",t("两版差异","Delta")],["pages",t("页面预览","Preview")],["merge",t("合并","Merge")]].map(([key,title])=>button("boardTab",title,"","",teamValue(key))).join("")}</div></div>
 <div id="checkPair"></div><div id="compareBody"></div><div id="compareFoot" class="compare-grid"></div>`);
 const change=()=>{comparison.selection=null;void drawComparison(comparison.tab)};
 $("#side0").onchange=()=>{
  const [left,right]=comparisonSides();
  if(left&&(!right||left.base!==right.base||left===right))$("#side1").value=rows.find(c=>c.base===left.base&&c!==left)?.id||"";
  change();
 };
 $("#side1").onchange=change;
 await drawComparison("both");
}

function reviewDiff(patch,single=false){
 // Omit storage metadata, keeping hunk headers, modes, binary notices and edits.
 let header=true;
 const lines=patch.split("\n").filter(line=>{
  if(line.startsWith("diff --git ")){header=true;return !single}
  if(line.startsWith("@@")||line==="GIT binary patch")header=false;
  return !header||!/^index [0-9a-f]+\.\.[0-9a-f]+(?: [0-7]+)?$|^(?:--- a\/|\+\+\+ b\/|--- \/dev\/null$|\+\+\+ \/dev\/null$)/.test(line);
 });
 if(lines.at(-1)==="")lines.pop();
 return diff(lines.join("\n"));
}
function showPairChecks(sides,checks){
 const blocked=taskLive()||state.background||sides.some(c=>c.applied||c.id===state.task.copyId&&state.task.page==="Applied");
 const summary=sides.map((c,i)=>{
  const check=checks[i];
  return `<details class="result-check" ${check?"":"inert"}>
    <summary><b class="ellipsis">${esc(copyTitle(c.name))}</b>
    <span class="ellipsis ${check?.passed?"is-pass":""}">${check?esc(check.finding):t("暂无检查记录","No check recorded")}</span>${check?icon("down",13):""}</summary>
    ${check?`<pre>${esc([check.check,check.log].filter(Boolean).join("\n"))}</pre>`:""}
   </details>`;
 });
 $("#checkPair").innerHTML=summary.join("")+button("boardChecks",t("检查两份","Check both"),"shield","micro",blocked?"disabled":"");
}

async function checkComparison(){
 const sides=comparisonSides();
 if(taskLive()||state.background||comparison.checking||sides.some(v=>!v))return;
 const session=comparison;
 session.checking=true;
 $("#compareBody").innerHTML=`<div class="board-loading"><i class="spinner"></i>${t("正在检查副本…","Checking copies…")}</div>`;
 $("#compareFoot").replaceChildren();
 $("#checkPair").replaceChildren();
 dialog.querySelectorAll(".compare-head button,.compare-head select").forEach(b=>b.disabled=true);
 // Use the same offline jobs, per-copy drafts and task controls as the workbench.
 try{
  for(const c of sides.reverse()){
   const next=await boardRpc("boardSwitch",copyRef(c));
   adoptCopy(next,"board",true);
   state=await boardRpc("boardCheck");
   render();
  }
 }finally{
  await finishComparisonChecks();
 }
}
async function finishComparisonChecks(){
 if(taskLive()||state.background||!comparison?.checking)return;
 comparison.checking=false;
 dialog.querySelectorAll(".compare-head button,.compare-head select").forEach(b=>b.disabled=false);
 await drawComparison(comparison.tab);
}

async function drawComparison(tab){
 const box=$("#compareBody");
 if(!box||comparison.checking)return;
 const sides=comparisonSides(),[a,b]=sides,token={};
 comparison.token=token;comparison.tab=tab;
 const valid=()=>box.isConnected&&dialog.open&&comparison?.token===token;
 dialog.querySelectorAll("[data-act=boardTab]").forEach(el=>el.setAttribute("aria-pressed",String(el.dataset.value===tab)));
 const foot=$("#compareFoot");foot.replaceChildren();foot.className="compare-grid";
 $("#dangerMessage").hidden=true;
 $("#checkPair").replaceChildren();
 box.innerHTML='<div class="board-loading"><i class="spinner"></i></div>';
 const warning=message=>box.innerHTML=`<p class="hint">${esc(message)}</p>`;
 if(!a||!b||a===b||a.base!==b.base){warning(t("选择两个起点相同的不同副本","Select two different copies with the same base"));return}
 try{
  const result=await boardRpc("boardCompare",{left:copyRef(a),right:copyRef(b)});
  if(!valid())return;
  showPairChecks(sides,result.checks);
  if(tab==="merge"){
   renderMerge(result,sides,box,foot);return;
  }
  if(tab==="pages"){
   box.innerHTML=`<div class="compare-grid"><div id="previewLeft"></div><div id="previewRight"></div></div>${previewNote()}`;
   await Promise.all([watchPreview(a,$("#previewLeft")),watchPreview(b,$("#previewRight"))]);
  }else{
   const delta=(patch,label)=>`<article class="compare-pane"><div class="between"><strong class="ellipsis">${esc(label)}</strong><span class="copy-metrics">${changeCount(summarizeChanges(patch))}</span></div>
    ${patch?reviewDiff(patch):`<div class="no-edits">${icon("check")}${t("内容一致","No differences")}</div>`}</article>`;
   box.innerHTML=tab==="both"?`<div class="compare-grid">${delta(result.left,copyTitle(a.name))}${delta(result.right,copyTitle(b.name))}</div>`:
    delta(result.delta,a.name+" → "+b.name);
  }
  if(valid()){
   foot.innerHTML=sides.map(c=>button("boardSelect",c.id===state.task.copyId?t("返回 ","Back to ")+copyTitle(c.name):t("打开 ","Open ")+copyTitle(c.name),"branch","secondary",teamValue(esc(c.id)))).join("");
   moveIntoPlace(box,0,3,.75);
  }
 }catch(e){if(valid())warning(e.message)}
}

function renderMerge(result,sides,box,foot){
 const {files,token}=result;
 if(!files.length){box.innerHTML=`<div class="no-edits">${t("两个副本都没有改动","Neither copy has changes")}</div>`;return}
 const conflict=f=>f.left&&f.right&&!f.same;
 const reset=comparison.selection&&comparison.selection.token!==token;
 if(comparison.selection?.token!==token){
  comparison.selection={token,name:comparison.next,choices:files.map(f=>conflict(f)?"":f.left?"left":"right")};
 }
 const selection=comparison.selection;
 const variants={delete:t("删除","Delete"),add:t("新增","Add"),edit:t("修改","Edit")};
 const option=(path,choice,label,selected)=>button("boardPick",label,"","",`data-value="${choice}" aria-pressed="${selected===choice}" title="${esc(path+" · "+label)}"`);
 const names=sides.map(c=>copyTitle(c.name));
 const parts=["left","right"].map(side=>result[side].split(/(?=^diff --git )/m));
 const positions=[0,0];
 const rows=files.map((f,i)=>{
  const pick=selection.choices[i],choices=[];
  const patches=["left","right"].map((side,j)=>{
   if(!f[side])return "";
   if(!f.same||!j)choices.push(option(f.path,side,f.same?t("两边一致","Identical"):names[j],pick));
   return parts[j][positions[j]++]||"";
  });
  choices.push(option(f.path,"base",(f.left||f.right)==="add"?t("跳过","Skip"):t("保留原版","Original"),pick));
  const kind=conflict(f)?t("冲突","Conflict"):variants[f.left||f.right];
  return {i,patches,isConflict:conflict(f),html:`<article class="merge-file" data-index="${i}">
    <div class="merge-row">
     <button class="merge-expand" data-expand="${i}" aria-expanded="false" title="${esc(f.path)}">${icon("right",14)}<span class="ellipsis">${esc(f.path)}</span></button>
     <span class="merge-kind" ${conflict(f)?'data-conflict':""}>${kind}</span>
     <div role="group" class="merge-options" aria-label="${esc(f.path)}">${choices.join("")}</div>
    </div>
   </article>`};
 });
 rows.sort((a,b)=>Number(b.isConflict)-Number(a.isConflict));
 box.innerHTML=`<div class="merge-top"><strong id="mergeCount" role="status"></strong>
  ${button("boardReload",t("刷新","Refresh"),"refresh","micro")}</div>
  <div id="mergeList">${rows.map(row=>row.html).join("")}</div>`;
 foot.className="merge-foot";
 foot.innerHTML=`<label for="mergeName">${t("新副本","New copy")}</label>
  <input id="mergeName" maxlength="48" value="${esc(selection.name)}" spellcheck="false">
  ${button("boardMerge",t("合并到新副本","Merge into new copy"),"branch","primary")}`;
 $("#mergeName").oninput=e=>{selection.name=e.target.value;syncMerge()};
 $("#mergeList").onclick=e=>{
  const b=e.target.closest("[data-expand]");if(!b)return;
  const row=b.closest("article"),expanded=b.getAttribute("aria-expanded")==="true";
  b.setAttribute("aria-expanded",String(!expanded));
  if(expanded){row.lastElementChild.remove();return}
  const entry=rows.find(r=>r.i===Number(b.dataset.expand));
  row.insertAdjacentHTML("beforeend",`<div class="compare-grid merge-diff">${entry.patches.map((p,j)=>`<div><b>${esc(names[j])}</b>${p?reviewDiff(p,true):t("无改动","No changes")}</div>`).join("")}</div>`);
 };
 syncMerge();
 if(reset)fail(Error(t("文件已变化，已重新载入改动，请核对选择。","Files changed. Review the refreshed choices.")));
}
function selectMergeFile(button,choice){
 const row=button.closest("article");
 comparison.selection.choices[Number(row.dataset.index)]=choice;
 for(const b of row.querySelectorAll("[data-act=boardPick]"))b.setAttribute("aria-pressed",String(b===button));
 syncMerge();
}
function syncMerge(){
 const {choices,name}=comparison.selection;
 const unresolved=choices.filter(x=>!x).length,count=choices.filter(x=>x&&x!=="base").length;
 for(const el of $("#mergeList").children){
  const missing=!choices[Number(el.dataset.index)];
  el.toggleAttribute("data-unresolved",missing);
  const kind=el.querySelector("[data-conflict]");
  if(kind)kind.textContent=missing?t("冲突","Conflict"):t("已处理","Resolved");
 }
 const total=t("已选 "+count+" 个文件",count+" files selected");
 $("#mergeCount").textContent=total+(unresolved?t(" · "+unresolved+" 个冲突待处理"," · "+unresolved+" unresolved"):"");
 $("#compareFoot [data-act=boardMerge]").disabled=!!unresolved||!count||!name.trim();
}
async function mergeReviewedFiles(){
 const [a,b]=comparisonSides(),{name,choices,token}=comparison.selection;
 const next=await boardRpc("boardMerge",{left:copyRef(a),right:copyRef(b),name:name.trim(),choices,token});
 adoptCopy(next);
 toast(t("已合并到 ","Merged into ")+copyTitle(state.task.copy));
}

async function watchPreview(row,node){
 if(!dialog.open||!node.isConnected)return;
 if(!document.hidden)await previewPage(row,node);
 if(node.isConnected&&dialog.open)setTimeout(()=>watchPreview(row,node),1500);
}
function previewNote(){
 return `<p class="preview-note">${t("自动刷新 · 脚本和网络已关闭","Auto-refresh · scripts and network disabled")}</p>`;
}
async function previewPage(row,node){
 const cmd=copyRef(row);
 if(!node.firstChild)node.innerHTML='<div class="board-loading"><i class="spinner"></i></div>';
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
  const prior=node.querySelector("iframe");
  if(prior?.src!==frame.src){
   if(prior&&$("#checkPair")){
    const summary=$("#checkPair").querySelectorAll(".result-check")[node.id==="previewRight"?1:0];
    if(summary){summary.open=false;summary.inert=true;summary.querySelector("span").textContent=t("页面已更新","Page updated");summary.querySelector("span").classList.remove("is-pass");summary.querySelector(".ico")?.remove()}
   }
   node.replaceChildren(frame);
  }
 }catch(e){if(node.isConnected)node.innerHTML=`<p class="hint">${esc(e.message)}</p>`}
}
