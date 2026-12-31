"use strict";

// Main pages share the space below the navigation bar. Keep the workbench
// mounted so its editor, selection and scroll containers survive page changes.
const stage=$("#stage"),pageMemory=new Map();
const destinations=["home","folder","history","teamManage","tasks","settings"];
let returnFocus;
function pageTab(id){
 if(destinations.includes(id))return id;
 if(id==="boardQueue")return "tasks";
 if(["teamAgents","models"].includes(id))return "teamManage";
 if(["compass","guide"].includes(id))return "settings";
 return "home";
}
function rememberPage(){
 if(!section||!destinations.includes(section))return;
 const search=panel.querySelector(".index-search input");
 if(section==="teamManage"&&!panel.querySelector(".agent-tabs"))return;
 pageMemory.set(section,{top:panel.scrollTop,query:search?.value||"",tab:currentTab(),scope:limitedIndex()});
}
function hide(){
 if(panel.hidden)return;
 cancelLookup();
 rememberPage();
 panel.hidden=true;panel.inert=true;panel.replaceChildren();
 stage.hidden=false;stage.inert=false;
 section="";setActive();
 moveIntoPlace(main,-8,0,.78);
 if(!dialog.open){
  const action=returnFocus?.dataset.act||"home";
  const previous=returnFocus?.isConnected?returnFocus:$(`aside [data-act="${CSS.escape(action)}"]`);
  const trigger=document.activeElement.matches("#rail button")?document.activeElement:previous||$("#rail button");
  trigger.focus({preventScroll:true});
 }
 returnFocus=null;
}
function pageBack(){
 if(section==="boardQueue")return taskCenter();
 if(section==="models"&&$("#base"))return modelsPanel("models");
 if(section==="guide"||section==="compass")return settingsPanel();
 if(section==="models"||section==="teamAgents")return teamHub("access");
 hide();
}
function openPage(id,title,content,actions=""){
 cancelLookup();
 const previous=section,primary=destinations.includes(id);
 if(previous!==id)rememberPage();
 const trigger=document.activeElement;
 if(panel.hidden||$("aside").contains(trigger))returnFocus=trigger;
 panel.dataset.fromAgents=id==="folder"&&previous==="teamManage"&&!$("aside").contains(trigger)?currentTab():"";
 stage.inert=true;stage.hidden=true;
 section=id;panel.dataset.page=id;setActive();
 const back=primary?"":square(pageTab(id)==="home"?"hide":"pageBack","back",t("返回","Back"));
 panel.innerHTML=`<div class="page-inner">
  <div class="page-head">${back}<h1 id="panelTitle" tabindex="-1">${esc(title)}</h1>${actions}</div>
  <p hidden class="hint bad break" role="alert" id="inlineError"></p>
  <div class="panelbody">${content}</div>
 </div>`;
 panel.inert=false;panel.hidden=false;
 syncTaskAccess();
 panel.scrollTop=pageMemory.get(id)?.top||0;
 if(!$("#rail").contains(trigger))$("#panelTitle").focus({preventScroll:true});
 if(id!==previous){
  const direction=Math.sign(destinations.indexOf(pageTab(id))-destinations.indexOf(pageTab(previous)));
  moveIntoPlace(panel.firstElementChild,direction*8,0,.7);
 }
}
const limitedIndex=()=>panel.querySelector(".index-filter button:last-child")?.getAttribute("aria-pressed")==="true";
function searchRow(id,placeholder,action=""){
 const projects=id==="path";
 const all=projects?t("全部项目","All projects"):t("全部会话","All chats");
 const subset=projects?t("已收藏","Pinned"):t("当前副本","This copy");
 return `<div class="index-bar">
  <div class="index-filter" role="group" aria-label="${t("显示范围","Show")}">
   <button type="button">${all}</button><button type="button">${icon(projects?"star":"branch",15)}${subset}</button>
  </div>
  <div class="index-search">${icon("search",17)}
  <input id="${id}" type="search" aria-label="${placeholder}" placeholder="${placeholder}" autocomplete="off" spellcheck="false">
  ${action?square(action,"next",t("打开","Open")):""}</div></div>`;
}
function bindIndex(input,container,filter,submit){
 const saved=pageMemory.get(section);
 input.value=saved?.query||"";
 const filters=[...panel.querySelectorAll(".index-filter button")];
 function choose(index,animate){
  filters.forEach((b,i)=>b.setAttribute("aria-pressed",String(i===index)));
  filter();
  if(animate)moveIntoPlace(container,0,3,.78);
 }
 filters.forEach((b,i)=>b.onclick=()=>{if(b.getAttribute("aria-pressed")!=="true")choose(i,true)});
 input.oninput=filter;choose(saved?.scope?1:0,false);
 panel.scrollTop=saved?.top||0;
 const rows=()=>[...container.querySelectorAll(".index-link")];
 input.onkeydown=e=>{
  if(e.isComposing)return;
  if(e.key==="Escape"&&input.value){
   e.preventDefault();e.stopPropagation();input.value="";filter();return;
  }
  if(e.key==="Enter"){e.preventDefault();submit()}
  if(e.key==="ArrowDown"){e.preventDefault();rows()[0]?.focus()}
 };
 container.onkeydown=e=>{
  if(e.isComposing||!e.target.matches(".index-link"))return;
  const items=rows(),i=items.indexOf(e.target);
  if(e.key==="ArrowUp"||e.key==="ArrowDown"){
   e.preventDefault();
   if(i===0&&e.key==="ArrowUp")input.focus();
   else items[i+(e.key==="ArrowUp"?-1:1)]?.focus();
  }
 };
 if(!panel.scrollTop&&(!document.documentElement.hasAttribute("data-keys")||!$("#rail").contains(document.activeElement)))input.focus({preventScroll:true});
}
function projectRows(list){
 const known=new Map(state.projects.map(p=>[p.path,p]));
 const rows=list.map(p=>{
  const recent=known.get(p.path),selected=state.task?.root===p.path;
  const pinned=recent?.favorite;
  const copy=selected?state.task.copy:recent?.copy;
  return `<div class="index-row">
   <button class="index-link" data-act="open" data-value="${esc(p.path)}" title="${esc(p.path)}" ${selected?'aria-current="true"':""}>
    ${icon("project",22)}<span class="index-label"><b class="ellipsis">${esc(p.label)}</b><bdi class="ellipsis">${esc(p.path)}</bdi></span>
    <span class="index-info">${selected?`<span class="in-use">${t("已打开","Open")}</span>`:""}
    ${copy?`${icon("branch",15)}<span class="ellipsis">${esc(copyTitle(copy))}</span>`:""}</span>
   </button>
   ${recent?square("favorite","star",pinned?t("取消收藏","Unpin"):t("收藏","Pin"),`data-value="${esc(p.path)}" aria-pressed="${!!pinned}"`):""}
  </div>`;
 });
 $("#projects").innerHTML=rows.join("")||`<div class="empty-index">${icon("folder",32)}${limitedIndex()&&!$("#path").value?t("尚未收藏项目","No pinned projects"):t("没有匹配的项目","No matching projects")}</div>`;
 syncTaskAccess();
 $("#projectCount").textContent=list.length+t(" 个项目"," projects");
}
function folderPanel(id){
 openPage(id,t("项目","Projects"),`
  ${searchRow("path",t("搜索项目或粘贴路径","Find a project or paste a path"),"pathOpen")}
  <div class="index-heading"><span id="projectCount"></span></div>
  <div id="projects"></div>`,button("browse",t("打开文件夹","Open folder"),"folder","primary"));
 const path=$("#path"),list=$("#projects");
 const found=[];
 const filter=()=>{
  const term=path.value.trim().toLowerCase();
  const projects=state.projects.slice().sort((a,b)=>Number(b.favorite)-Number(a.favorite));
  const known=new Set(projects.map(p=>p.path));
  projects.push(...found.filter(p=>!known.has(p.path)));
  projectRows(projects.filter(p=>(!limitedIndex()||p.favorite)&&(p.path+p.label).toLowerCase().includes(term)));
 };
 bindIndex(path,list,filter,()=>$('[data-act="pathOpen"]').click());
 rpc("find",{text:""}).then(rows=>{
  if(!path.isConnected)return;
  const focused=list.contains(document.activeElement)?document.activeElement:null;
  found.push(...rows);filter();
  if(focused)focusEntry(list,focused.dataset.act,focused.dataset.value);
  else if(!path.value&&panel.scrollTop===0)panel.scrollTop=pageMemory.get(id)?.top||0;
 }).catch(err=>{if(path.isConnected)fail(err)});
}
function focusEntry(list,action,value){
 const item=[...list.querySelectorAll("[data-act]")].find(b=>b.dataset.act===action&&b.dataset.value===value);
 item?.focus({preventScroll:true});
}
function refreshProjectRow(value){
 const list=$("#projects");
 const origin=new Map([...list.querySelectorAll(".index-link")].map(link=>[link.dataset.value,link.getBoundingClientRect().top]));
 $("#path").oninput();
 focusEntry(list,"favorite",value);
 if(!list.contains(document.activeElement))$("#path").focus({preventScroll:true});
 for(const link of list.querySelectorAll(".index-link")){
  const dy=origin.get(link.dataset.value)-link.getBoundingClientRect().top;
  if(dy)moveIntoPlace(link.parentElement,0,Math.sign(dy)*Math.min(Math.abs(dy),32),.86);
 }
}

function diffPanel(id){
  const d=state.task;
  openPage(id,t("查看改动","Changes"),d?`${crumb(d)}${d.patch?diff(d.patch):`<p class="hint">${t("暂无待写回的改动","No pending changes")}</p>`}${d.log?`<details><summary>${t("检查日志","Check log")}</summary><pre>${esc(d.log)}</pre></details>`:""}${d.page==="Results"?button("hide",t("回到成果页","Show results"),"back","secondary full"):""}`:line("folder",t("选择项目","Select project"),t("打开项目查看待审查的改动","Open a project to review pending changes"),"folder"));
}

const panelViews = {
 history: historyPanel,
 folder: folderPanel,
 models: modelsPanel,
 compass: modePanel,
 diff: diffPanel,
 settings: settingsPanel,
 safety: settingsPanel
};
async function show(id) {
 if(id===section)return;
 if (Object.hasOwn(panelViews, id)) return panelViews[id](id);
}

function commands(){
 if(state.race||state.team){
  toast(t("任务结束后可切换","Available after this task"));return;
 }
 const choices=[
  ["home",t("工作台","Studio"),"home"],
  ...(projectKey()&&!taskLive()?[["boardNew",t("新建副本","New copy"),"plus"],["boardSaves",t("存档记录","Saves"),"history"],["boardCompare",t("对比副本","Compare copies"),"race"],["boardActivity",t("任务详情","Task details"),"chat"]]:[]),
  ["tasks",t("任务","Tasks"),"tasks"],
  ["folder",t("我的项目","Projects"),"folder"],
  ["history",t("历史会话","Conversations"),"history"],["teamManage",t("Agent 管理","Agent manager"),"teamManage"],
  ["models",t("接入模型","Models"),"code"],["settings",t("设置 · 外观","Settings · Appearance"),"settings"],
  ["guide",t("快速开始","Quick start"),"book"]
 ];
 dialog.onscroll=null;dialog.dataset.dismiss="close";
 dialog.innerHTML=`<div class="row">${icon("search")}<input id="findCommand" aria-label="${t("快速切换","Switch")}" autocomplete="off" placeholder="${t("跳转到…","Go to…")}">${square("close","close",t("关闭","Close"))}</div><div id="commands"></div>`;
 const field=$("#findCommand"),list=$("#commands");
 let index=0;
 function filter(){
  list.innerHTML=choices.filter(([action,name])=>(action+name).toLowerCase().includes(field.value.trim().toLowerCase())).map(([id,name,ico])=>line("go",name,"",ico,false,id)).join("")||`<p class="sub">${t("没有匹配项","No matches")}</p>`;
  list.querySelector("button")?.classList.add("chosen");index=0;
 }
 field.oninput=filter;
 field.onkeydown=e=>{
  const rows=list.querySelectorAll("button");
  if(e.isComposing||!rows.length)return;
  if(e.key==="Enter"){e.preventDefault();rows[index].click();return}
  if(!["ArrowUp","ArrowDown"].includes(e.key))return;
  e.preventDefault();
  rows[index].classList.remove("chosen");
  index=(index+(e.key==="ArrowDown"?1:-1)+rows.length)%rows.length;
  rows[index].classList.add("chosen");rows[index].scrollIntoView({block:"nearest"});
 };
 filter();dialog.showModal();dialog.scrollTop=0;field.focus();
}
