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
 document.querySelectorAll("#themes button").forEach(b=>b.setAttribute("aria-pressed",String(b.dataset.value===p.theme)));
 const check=$("#reduced");
 if(check)check.checked=!!p.reduced;
}
night.addEventListener("change",()=>{if(state)applyAppearance()});
async function saveAppearance(change){
 try{state.prefs=await rpc("preferences",change)}
 finally{applyAppearance()}
}
function appearance(){
 return `<h3>${t("外观","Appearance")}</h3><div id="themes">${[
  ["system",t("跟随系统","System")],["light",t("浅色","Light")],["dark",t("深色","Dark")]
 ].map(([v,title])=>button("theme",title,"","",`data-value="${v}" aria-pressed="${state.prefs?.theme===v}"`)).join("")}</div>
 <label class="row pad"><input id="reduced" data-act="reduced" type="checkbox" ${state.prefs?.reduced?"checked":""}>${t("减少动态效果","Reduce motion")}</label>
 <div class="between sub">${t("快速切换","Quick switch")}<kbd>Ctrl + K</kbd></div>`;
}
function welcome(detail=false){
 return `<section id="${detail?"quickStart":"welcome"}" class="welcome">
 ${detail?"":`<div class="between"><strong>${t("快速开始","Quick start")}</strong>${square("guided","close",t("收起引导","Dismiss"))}</div>`}
 <div class="start-links">
 ${line("tryTeam",t("试试团队协作","Try a team"),t("离线演示 · 无需账号","Offline · No account"),"team")}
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

function settingsPanel(){
  drawer("settings",t("设置","Settings"),`${appearance()}<h3>${t("联网权限","Network access")}</h3>${state.online?line("lock",t("锁定离线","Lock offline"),t("本次启动期间停用联网功能","Until you restart mOne"),"lock"): `<p class="hint">${t("已锁定离线，重启后可恢复。","Offline until restart.")}</p>`}
   <h3>${t("界面语言","Language")}</h3><div class="list">
   ${line("lang","简体中文","","",state.lang==="zh","zh")}
   ${line("lang","English","","",state.lang==="en","en")}</div>
   <h3>${t("工作台","Studio")}</h3>
   ${line("compass",t("运行方式","Run mode"),label(),"compass")}
   ${line("guide",t("快速开始","Quick start"),"","book")}
   ${line("lab",t("实验室","Lab"),t("离线演示","Offline demos"),"lab")}
   <h3>${t("本机环境","Local environment")}</h3>
   <div class="hint break">mOne v${esc(state.version)}<br>OpenCode · ${esc(state.opencode||t("未安装","Not installed"))}<br>Codex · ${esc(state.cli||t("未检测到","Not detected"))}<br>${t("隔离工具","Sandbox")} · ${esc(state.sandbox||t("未安装","Not installed"))}</div>`);
}

async function appearanceAction(action,value,source){
  await saveAppearance(action==="theme"?{theme:value}:action==="reduced"?{reduced:source.checked}:{guided:true});
  if(action==="guided")$("#welcome")?.remove();
}
