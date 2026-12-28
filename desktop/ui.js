"use strict";
// Shared shell elements and presentation helpers. No worker calls.

const $=s=>document.querySelector(s);
const panel=$("#panel"), dialog=$("#dialog"), main=$("#main");
const esc=x=>String(x??"").replace(/[&<>"']/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c]));
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));

const t=(zh,en)=>state?.lang==="en"?en:zh;

let timer;
function toast(message) {
 const node=$("#toast"); node.textContent=message;node.classList.add("show");
 clearTimeout(timer);timer=setTimeout(()=>node.classList.remove("show"),3500);
}
function fail(err) {
 const target=dialog.open?$("#dangerMessage"):panel.hidden?null:$("#inlineError");
 if(target){target.textContent=err.message;target.hidden=false}
 else toast(err.message);
}
function button(action,text,name="",cls="secondary",extras=""){
 return `<button type="button" class="${cls}" data-act="${action}" ${extras}>${name?icon(name):""}${esc(text)}</button>`;
}
function square(action,name,text,extra=""){
 return button(action,"",name,"square",`aria-label="${esc(text)}" title="${esc(text)}" ${extra}`);
}
function line(act,name,detail,ico,on=false,value="",disabled=false) {
 return `<button type="button" class="line ${on?"chosen":""}" ${disabled?"disabled":""} data-act="${act}" data-value="${esc(value)}" title="${esc(detail||name)}">
 ${ico?`<span class="mark">${icon(ico,19)}</span>`:""}<span class="copy"><b class="ellipsis">${esc(name)}</b>${detail?`<small class="ellipsis">${esc(detail)}</small>`:""}</span>${on?icon("check",16):icon("right",14)}</button>`;
}

function crumb(d){return `<div class="meta"><span>${t("副本","Copy")} ${esc(d.copy)}</span><bdi class="ellipsis" title="${esc(d.root)}">${esc(d.root)}</bdi></div>`}
function diff(patch){
 return `<div class="diff">${patch.split("\n").map(l=>{
   const type=l.startsWith("diff --git")?"file":l.startsWith("@@")?"chunk":l[0]==="+"?"plusline":l[0]==="-"?"minusline":"";
   return `<span class="${type}">${esc(l)}</span>`;
 }).join("")}</div>`;
}
function modal(title,body,ok,label,cancel="close"){
 dialog.innerHTML=`<div class="between"><h2>${esc(title)}</h2>${square(cancel,"close",t("关闭","Close"))}</div>${body}<p hidden id="dangerMessage" class="hint bad"></p><div class="actions">${button(cancel,t("取消","Cancel"))}${button(ok,label,"check","primary")}</div>`;
 dialog.dataset.dismiss=cancel;
 if(!dialog.open)dialog.showModal();
 dialog.scrollTop=0;
}

function reviewGate(id,action){
 const approve=dialog.querySelector(`[data-act="${id}"]`);
 const check=()=>{
  const blocked=dialog.scrollHeight-dialog.scrollTop-dialog.clientHeight>4;
  if(approve.dataset.blocked===String(blocked))return;
  approve.dataset.blocked=String(blocked);
  approve.disabled=blocked;
  approve.innerHTML=approve.disabled?icon("down")+t("向下滚动核对","Scroll to review"):icon("check")+esc(action);
 };
 dialog.onscroll=check;
 check();
}
dialog.addEventListener("cancel",e=>{e.preventDefault();dialog.querySelector(`[data-act="${dialog.dataset.dismiss}"]`)?.click()});
dialog.addEventListener("close",()=>{if(!dialog.open){dialog.onscroll=null;setTimeout(()=>{if(!dialog.open)dialog.replaceChildren()},145)}});

function resizeHandle(){
 const handle=document.createElement("div");
 handle.id="resizePanel";handle.title=t("拖动调整宽度，双击还原","Drag to resize, double-click to reset");
 panel.prepend(handle);
 handle.onpointerdown=e=>{
  if(e.button!==0)return;
  e.preventDefault();handle.setPointerCapture(e.pointerId);
  panel.classList.add("resizing");
 };
 handle.onpointermove=e=>{
  if(handle.hasPointerCapture(e.pointerId)){
   const left=panel.getBoundingClientRect().left;
   panel.style.width=Math.min(650,Math.max(335,e.clientX-left))+"px";
  }
 };
 handle.onlostpointercapture=()=>panel.classList.remove("resizing");
 handle.ondblclick=()=>panel.style.removeProperty("width");
}
