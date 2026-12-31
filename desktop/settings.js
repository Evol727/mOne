"use strict";

const night=matchMedia("(prefers-color-scheme: dark)");
let previousNight;
function applyAppearance(){
 const p=state.prefs||{},dark=p.theme==="dark"||(!p.theme||p.theme==="system")&&night.matches;
 document.documentElement.toggleAttribute("data-dark",dark);
 document.documentElement.toggleAttribute("data-still",!!p.reduced);
 if(previousNight!==dark){
  frameTheme(dark);
  previousNight=dark;
 }
 document.querySelectorAll("#themes button").forEach(b=>b.setAttribute("aria-pressed",String(b.dataset.value===(p.theme||"system"))));
 const check=$("#reduced");
 if(check)check.checked=!!p.reduced;
 if($("#notifications"))$("#notifications").checked=!p.silent;
}
night.addEventListener("change",()=>{if(state)applyAppearance()});
async function saveAppearance(change){
 try{state.prefs=await rpc("preferences",change)}
 finally{applyAppearance()}
}
function appearance(){
 const themes=[["system",t("跟随系统","System")],["light",t("浅色","Light")],["dark",t("深色","Dark")]];
 return `<div id="themes">${themes.map(([v,title])=>`<button data-act="theme" data-value="${v}" aria-pressed="${(state.prefs?.theme||"system")===v}">
  <span class="theme-preview" aria-hidden="true"><i></i><i></i><i></i></span>
  <span>${title}${icon("check",15)}</span></button>`).join("")}</div>
  <label class="setting-row">${t("减少动态效果","Reduce motion")}<input id="reduced" role="switch" data-act="reduced" type="checkbox" ${state.prefs?.reduced?"checked":""}></label>
  <div class="setting-row">${t("界面语言","Language")}<div class="languages">
  ${[["zh","简体中文"],["en","English"]].map(([val,txt])=>button("lang",txt,"","",`data-value="${val}" aria-pressed="${state.lang===val}"`)).join("")}</div></div>`;
}
function welcome(detail=false){
 return `<section id="${detail?"quickStart":"welcome"}" class="welcome">
 ${detail?"":`<div class="between"><strong>${t("快速开始","Quick start")}</strong>${square("guided","close",t("收起引导","Dismiss"))}</div>`}
 <div class="start-links">
 ${line("teamManage",t("本机 Agent","Local agents"),t("正在检测…","Checking…"),"teamManage")}
 ${line("models",t("接入模型","Connect a model"),state.models.some(m=>m.ready)?t("管理已添加的 API","Manage APIs"):t("使用自己的 API","Use your API"),"code")}</div>
 ${detail?`<p class="sub break" role="status"></p>${line("browse",t("打开项目","Open a folder"),t("选择本地文件夹","Choose a local folder"),"folder")}`:""}</section>`;
}
async function detectWelcome(detail=false){
 const area=$(detail?"#quickStart":"#welcome");
 if(!area)return;
 let names=state.cli?["Codex"]:[];
 try{
  const detected=await rpc("discoverAgents");
  names=[...new Set(names.concat(directAgents({detected}).map(a=>a.name)))];
 }catch{}
 if(!area.isConnected)return;
 const hint=area.querySelector('[data-act="teamManage"] small');
 hint.textContent=names.length?names.join(" · "):t("添加或配对","Add or pair");
 hint.title=hint.textContent;
 if(detail)area.querySelector("p").textContent=names.length?
  t("检测到命令行程序，登录状态由各 Agent 管理。","Local tools detected. Each agent manages its own sign-in."):
  t("未发现可直接调用的命令行程序。可配对外部 Agent，或使用内置 OpenCode 接入 API。","No local CLI found. Pair an agent or use your API with bundled OpenCode.");
}

function settingsPanel(id="settings"){
 const environment=[
  ["mOne","v"+state.version],["OpenCode",state.opencode],["Codex",state.cli],[t("隔离工具","Sandbox"),state.sandbox]
 ];
 openPage("settings",t("设置","Settings"),`
  <section class="settings-section">
   <h2>${t("外观与语言","Appearance")}</h2>
   <div>${appearance()}</div>
  </section>
  <section class="settings-section">
   <h2>${t("工作台","Studio")}</h2>
   <div>
    <label class="setting-row">${t("后台任务完成时通知","Notify when tasks finish in the background")}<input id="notifications" role="switch" type="checkbox" data-act="notifications" ${state.prefs?.silent?"":"checked"}></label>
    <div class="setting-row">${t("快速切换","Quick switch")}<kbd>Ctrl + K</kbd></div>
    ${line("compass",t("运行方式","Run mode"),label(),"compass")}
    ${line("guide",t("快速开始","Quick start"),"","book")}
   </div>
  </section>
  <section class="settings-section" id="networkSettings">
   <h2>${t("联网权限","Network access")}</h2>
   <div>${state.online?line("lock",t("锁定离线","Lock offline"),t("本次启动期间停用联网功能","Until you restart mOne"),"lock"):`<p class="hint">${t("已锁定离线，重启后可恢复。","Offline until restart.")}</p>`}</div>
  </section>
  <section class="settings-section">
   <h2>${t("本机环境","Local environment")}</h2>
   <dl>${environment.map(([name,path])=>`<dt>${name}</dt><dd class="break">${esc(path||t("未检测到","Not found"))}</dd>`).join("")}</dl>
  </section>`);
 if(id==="safety"){
  $("#networkSettings").scrollIntoView({block:"center"});
  $("#networkSettings button")?.focus({preventScroll:true});
 }
}

async function appearanceAction(action,value,source){
  await saveAppearance(action==="theme"?{theme:value}:action==="reduced"?{reduced:source.checked}:action==="notifications"?{silent:!source.checked}:{guided:true});
  if(action==="guided")$("#welcome")?.remove();
}
