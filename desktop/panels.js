"use strict";
// Drawer lifecycle, project selection and the quick switcher.

let clearPanel;
function hide(){
 cancelLookup();
 const refocus=panel.contains(document.activeElement)&&!dialog.open;
 panel.hidden=true;panel.inert=true;$("#shade").hidden=true;section="";setActive();
 if(refocus)$("#prompt")?.focus({preventScroll:true});
 clearTimeout(clearPanel);clearPanel=setTimeout(()=>{if(panel.hidden)panel.replaceChildren()},155);
}
function drawer(id,title,content,wide=false){
 cancelLookup();
 panel.dataset.fromAgents=id==="folder"&&section==="teamManage"?currentTab():"";
 section=id;setActive();
 $("#shade").hidden=false;
 panel.classList.toggle("wide",wide);
 panel.innerHTML=`<div class="between"><h2>${esc(title)}</h2>${square("hide","close",t("关闭","Close"))}</div><div class="panelbody">${content}<div hidden class="hint bad break" id="inlineError"></div></div>`;
 clearTimeout(clearPanel);panel.inert=false;panel.hidden=false;panel.scrollTop=0;
 resizeHandle();
}
function projectRows(list){
 const items=list.map(p=>{
   const known=state.projects.find(x=>x.path===p.path);
   return `<div class="pair">${line("open",p.label,p.path,"folder",state.task?.root===p.path,p.path)}${known?square("favorite","star",known.favorite?t("取消收藏","Unpin"):t("收藏","Pin"),`data-value="${esc(p.path)}" aria-pressed="${known.favorite}"`):""}</div>`;
 });
 $("#projects").innerHTML=items.join("")||`<div class="hint">${t("没有匹配的项目，可选择文件夹。","No matching project. Choose a folder.")}</div>`;
}

function folderPanel(id){
  drawer(id,t("我的项目","Projects"),`${button("browse",t("打开项目文件夹","Open a folder"),"plus","secondary full")}
  <div class="row pad"><input id="path" spellcheck="false" placeholder="${t("搜索项目或粘贴路径","Search or paste a path")}">${square("pathOpen","next",t("打开","Open"))}</div>
  <h3>${t("收藏与本机项目","Pinned & local projects")}</h3><div class="list" id="projects"></div>`);
  const path=$("#path");
  let projects=state.projects.slice().sort((a,b)=>+b.favorite-+a.favorite);
  const filter=()=>projectRows(projects.filter(p=>(p.path+p.label).toLowerCase().includes(path.value.trim().toLowerCase())));
  path.oninput=filter;filter();
  path.onkeydown=e=>{if(e.key==="Enter"&&!e.isComposing)$('[data-act="pathOpen"]').click()};
  path.focus({preventScroll:true});
  rpc("find",{text:""}).then(found=>{
   if(!path.isConnected||panel.hidden)return;
   const known=new Set(projects.map(p=>p.path));
   projects.push(...found.filter(p=>!known.has(p.path)));filter();
  }).catch(err=>{if(path.isConnected&&!panel.hidden)fail(err)});
}

function labPanel(id){
  drawer(id,t("实验室","Lab"),`${line("teamDemo",t("团队协作演示","Try a team"),t("规划、实现、检查和独立审查","Plan, implement, check and review"),"team")}
  ${line("raceDemo",t("双方案竞赛演示","Try a comparison"),t("同一起点，比较两种包邮方案","Two shipping rules from the same save"),"race")}
  ${line("demo",t("体验一次完整修改","Try an offline edit"),t("修改、检查、审查与恢复","Edit, check, review and restore"),"lab")}
  <div class="hint">${t("用临时项目演示整个流程。无需登录，不使用模型额度。","A temporary project, no sign-in or model calls.")}</div>`);
}
function diffPanel(id){
  const d=state.task;
  drawer(id,t("查看改动","Changes"),d?`${crumb(d)}${d.patch?diff(d.patch):`<p class="hint">${t("暂无待写回的改动","No pending changes")}</p>`}${d.log?`<details><summary>${t("检查日志","Check log")}</summary><pre>${esc(d.log)}</pre></details>`:""}${d.page==="Results"?button("hide",t("回到成果页","Show results"),"back","secondary full"):""}`:line("folder",t("选择项目","Select project"),t("打开项目查看待审查的改动","Open a project to review pending changes"),"folder"),true);
}

const panelViews = {
 history: historyPanel,
 folder: folderPanel,
 models: modelsPanel,
 compass: modePanel,
 lab: labPanel,
 diff: diffPanel,
 settings: settingsPanel,
 safety: settingsPanel
};
async function show(id) {
 if (id === section) return hide();
 if (Object.hasOwn(panelViews, id)) return panelViews[id](id);
}

function commands(){
 if(state.race||state.team||state.task?.page==="Running"){
  toast(t("任务结束后可切换","Available after this task"));return;
 }
 const choices=[
  ["home",t("工作台","Studio"),"home"],
  ...(projectKey()?[["boardNew",t("新建副本","New copy"),"plus"],["boardSaves",t("存档记录","Saves"),"history"],["boardCompare",t("对比副本","Compare copies"),"race"],["boardActivity",t("任务详情","Task details"),"chat"]]:[]),
  ["folder",t("我的项目","Projects"),"folder"],
  ["history",t("历史会话","Conversations"),"history"],["teamManage",t("Agent 管理","Agent manager"),"teamManage"],
  ["models",t("接入模型","Models"),"code"],["settings",t("设置 · 外观","Settings · Appearance"),"settings"],
  ["guide",t("快速开始","Quick start"),"book"]
 ];
 dialog.onscroll=null;dialog.dataset.dismiss="close";
 dialog.innerHTML=`<div class="row"><input id="findCommand" autocomplete="off" placeholder="${t("跳转到…","Go to…")}">${square("close","close",t("关闭","Close"))}</div><div id="commands"></div>`;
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
