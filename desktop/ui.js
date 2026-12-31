"use strict";
// Shared shell elements and presentation helpers. No worker calls.

const $=s=>document.querySelector(s);
const panel=$("#panel"), dialog=$("#dialog"), main=$("#main");
const esc=x=>String(x??"").replace(/[&<>"']/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c]));
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));

// Restrict animation to the content that actually changed. The surrounding
// controls stay in place and remain usable if a second action interrupts it.
const reducedMotion=matchMedia("(prefers-reduced-motion: reduce)");
function moveIntoPlace(node,x=0,y=0,opacity=.55){
 for(const anim of node.getAnimations())if(anim.id==="move-in")anim.cancel();
 if(reducedMotion.matches||document.documentElement.matches("[data-still],[data-keys]"))return;
 const easing=getComputedStyle(node).getPropertyValue("--ease").trim();
 node.animate([{opacity,transform:`translate(${x}px,${y}px)`},{opacity:1,transform:"none"}],
  {id:"move-in",duration:160,easing});
}

const t=(zh,en)=>state?.lang==="en"?en:zh;

let timer;
function toast(message,ms=3500) {
 const node=$("#toast"); node.textContent=message;node.classList.add("show");
 clearTimeout(timer);timer=setTimeout(()=>node.classList.remove("show"),ms);
}
function fail(err) {
 const target=dialog.open?$("#dangerMessage"):panel.hidden?null:$("#inlineError");
 if(target){target.textContent=err.message;target.hidden=false;target.scrollIntoView({block:"nearest"})}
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
let clearDialog;
dialog.addEventListener("close",()=>{
 if(dialog.open)return;
 dialog.onscroll=null;
 clearTimeout(clearDialog);
 clearDialog=setTimeout(()=>{if(!dialog.open)dialog.replaceChildren()},220);
});
