"use strict";
// Only the model editor owns the pending lookup and the profile being edited.

const current=()=>state.models[state.selected];
const modelName=()=>current()?.model||t("ChatGPT 登录","ChatGPT login");
const modelMode=()=>["codex","opencode"].includes(state.mode);
const modes=()=>({opencode:current()?"OpenCode · "+current().model:t("接入模型","Connect a model"),codex:modelName(),inspect:t("本地检查","Local checks"),isolated:t("隔离运行","Isolated")});
const label=()=>state.task?.demo?t("离线演示","Offline demo"):modes()[state.mode];
const wires={responses:"Responses",chat:"Chat Completions",messages:"Messages"};

function modelsPanel(id){
  if(!state.online){drawer(id,t("模型与 API","Models & API"),`<p class="hint">${t("已锁定离线。重启后可以切换模型。","Offline until restart.")}</p>`);return}
  drawer(id,t("模型与 API","Models & API"),`
   ${button("teamConnections",t("返回 Agent 管理","Back to agents"),"back","micro")}
   ${button("add",t("接入模型","Connect a model"),"plus","primary full")}
   ${state.opencode?`<p class="hint">${t("已内置 OpenCode。连接第三方 API 即可使用，无需 ChatGPT 账号。","OpenCode is included. Connect an API without a ChatGPT account.")}</p>`:""}
   ${state.cli?line("select",t("ChatGPT 登录","ChatGPT login"),t("使用本机 Codex","Use local Codex"),"chat",state.selected===null&&state.mode==="codex",""):""}
   <h3>${t("自定义模型","Custom models")}</h3><div class="list">
   ${state.models.map((p,i)=>`<div class="pair">${line("select",p.model,p.ready?wires[p.wire]+" · "+p.base:t("需要密钥","Key required"),"models",state.selected===i&&modelMode(),i)}${square("edit","edit",t("编辑","Edit"),`data-value="${i}"`)}</div>`).join("")||`<p class="hint">${t("填入地址和密钥，即可查询服务商的模型列表。","Connect an API to find available models.")}</p>`}</div>
   ${!state.cli&&!state.opencode?`<p class="hint warn">${t("使用模型需要安装本机 Codex CLI。","Install Codex CLI to use models.")}</p>`:""}`);
}
function modePanel(id){
  drawer(id,t("运行方式","Run mode"),`<div class="list">
   ${state.opencode?line("mode",t("内置 OpenCode","Bundled OpenCode"),current()?.model||t("连接第三方 API，无需登录","Connect an API without signing in"),"models",state.mode==="opencode","opencode",!state.online):""}
   ${line("mode",t("本机 Codex","Local Codex"),state.cli?modelName():t("未找到 Codex CLI","Codex CLI not found"),"terminal",state.mode==="codex","codex",!state.cli||!state.online)}
   ${line("mode",t("隔离运行","Isolated Codex"),state.sandbox&&state.isolatedReady?t("OpenAI API 单独计费","OpenAI API charges apply"):t("需隔离工具与 FON_OPENAI_API_KEY","Needs sandbox & FON_OPENAI_API_KEY"),"shield",state.mode==="isolated","isolated",!state.online||!state.sandbox||!state.isolatedReady)}
   ${line("mode",t("本地检查","Local checks"),t("在副本中检查，不调用 AI","Check the copy without AI"),"check",state.mode==="inspect","inspect")}</div>
`);
}

const {editModel, cancelLookup, modelActions} = (() => {
const suffix={responses:"/responses",chat:"/chat/completions",messages:"/messages"};
let lookupToken=0, lookupRunning=false, editIndex=null, duplicate=false, wire="responses", deleteIndex;
function cancelLookup(){
 ++lookupToken;
 if(lookupRunning)rpc("lookupCancel").catch(()=>{});
 lookupRunning=false;
}
function editModel(index=null,clone=false){
 editIndex=index;duplicate=clone;
 const p=state.models[index];wire=p?.wire||(state.opencode?"chat":"responses");
 drawer("models",clone?t("同一 API 添加模型","Add on same API"):p?t("编辑模型","Edit model"):t("接入模型","Connect a model"),`
 <div id="protocols">${Object.entries(wires).map(([key,name])=>button("wire",name,"","",`data-value="${key}"`)).join("")}</div>
 <label for="base" class="field">Base URL</label><input id="base" spellcheck="false" autocomplete="off" placeholder="https://api.example.com/v1">
 <p id="target" class="sub tiny pad"></p>
 <label for="secret" class="field">API Key</label><div class="row"><input id="secret" type="password" autocomplete="new-password" spellcheck="false">${square("eye","eye",t("显示或隐藏密钥","Show or hide key"))}</div>
 <label class="row"><input type="checkbox" id="remember" ${p?.temporary?"":"checked"}>${t("用 Windows 账户加密保存密钥","Protect key with Windows account")}</label>
 <label for="model" class="field">${t("模型 ID","Model ID")}</label>
 <div class="row"><input id="model" autocomplete="off" spellcheck="false" placeholder="${t("检测或手动填写","Find or enter ID")}">${button("lookup",t("检测模型","Find models"),"search","secondary",`id="detect"`)}</div>
 <div id="results"></div>
 <p class="sub tiny pad">${t("检测会带密钥查询 /models，不发送任务或代码。请选择支持流式输出和工具调用的模型。","Find uses your key to query /models. Choose a model with streaming and tool support.")}</p>
 <div class="actions spread">${button("backModels",t("返回","Back"),"back")}${button("save",t("保存并使用","Save & use"),"check","primary")}</div>
 ${p&&!clone?`<div class="actions">${button("duplicate",t("同 API 新增","Duplicate"),"copy","quiet")}${button("delete",t("删除","Delete"),"trash","danger")}</div>`:""}
 `,true);
 $("#base").value=p?.base||"";
 $("#model").value=clone?"":p?.model||"";
 $("#base").oninput=()=>protocol();
 $("#secret").oninput=()=>invalidate(true);
 $("#model").oninput=()=>delete $("#model").dataset.detected;
 $("#secret").onkeydown=e=>{if(e.key==="Enter"&&!$("#model").value&&!e.isComposing)$("#detect").click()};
 protocol();
}
function splitURL(){
 const raw=$("#base").value.trim().replace(/\/+$/,"");
 const detected=Object.keys(suffix).find(k=>raw.split("://")[1]?.endsWith(suffix[k]));
 return [detected?raw.slice(0,-suffix[detected].length):raw,detected];
}
function protocol(change){
 const [base,detected]=splitURL();
 if(change&&detected&&change!==detected)$("#base").value=base;
 wire=change||detected||wire;
 document.querySelectorAll("#protocols button").forEach(b=>b.classList.toggle("chosen",b.dataset.value===wire));
 $("#target").textContent="→ "+(base||"https://api.example.com/v1")+suffix[wire];
 const p=state.models[editIndex];
 $("#secret").placeholder=p?.hasKey&&base===p.base?t("留空沿用当前密钥","Blank keeps current key"):t("只填密钥，本机服务可留空","Key only, optional for loopback");
 invalidate(true);
}
function fields(){
 return {base:$("#base").value,key:$("#secret").value,wire,model:$("#model").value,remember:$("#remember").checked,index:editIndex,duplicate};
}
function invalidate(changed=false){
 if(changed&&$("#model").dataset.detected){
  $("#model").value="";delete $("#model").dataset.detected;
 }
 cancelLookup();$("#inlineError").hidden=true;$("#results").replaceChildren();
 $("#detect").innerHTML=icon("search")+t("检测模型","Find models");
}
async function lookup(){
 if(lookupRunning){invalidate();return}
 invalidate();
 const token=lookupToken;
 lookupRunning=true;
 $("#detect").innerHTML='<span class="spinner"></span>'+t("取消","Cancel");
 try{
  await rpc("lookup",fields());
  let ids=null;
  while(token===lookupToken&&!ids){
   await wait(110);
   if(token!==lookupToken)return;
   ids=await rpc("lookupPoll");
  }
  if(token!==lookupToken)return;
  if(ids.length===1&&!$("#model").value){$("#model").value=ids[0];$("#model").dataset.detected="1";toast(t("已填入模型 ID","Model ID filled"));return}
  $("#results").innerHTML=`<input id="filter" placeholder="${t("搜索模型","Search models")} · ${ids.length}"><div id="choices"></div>`;
  const filter=()=>{
   const term=$("#filter").value.trim().toLowerCase();
   const filtered=ids.filter(x=>x.toLowerCase().includes(term));
   $("#choices").innerHTML=filtered.slice(0,150).map(x=>button("pick",x,"","",`data-value="${esc(x)}"`)).join("")||`<p class="hint">${t("没有匹配的模型","No matches")}</p>`;
   if(filtered.length>150)$("#choices").insertAdjacentHTML("beforeend",`<p class="hint">${t("输入关键词查看更多","Narrow the search for more results")}</p>`);
  };
  $("#filter").oninput=filter;filter();$("#filter").focus();
 }catch(err){if(token===lookupToken)fail(err)}
 finally{if(token===lookupToken){lookupRunning=false;$("#detect").innerHTML=icon("search")+t("检测模型","Find models")}}
}
const modelActions = {
 backModels: () => { hide(); return show("models"); },
 add: () => editModel(),
 edit: value => editModel(Number(value)),
 duplicate: () => editModel(editIndex, true),
 wire: value => protocol(value),
 eye() { const input = $("#secret"); input.type = input.type === "password" ? "text" : "password"; },
 pick(value) {
  $("#model").value = value;
  $("#model").dataset.detected = "1";
  invalidate();
 },
 // A second click cancels discovery, so don't lock the window while polling.
 lookup() { void lookup(); },
 async save() {
  await update("save", fields());
  toast(t("模型已保存","Model saved"));
 },
 delete() {
   deleteIndex=editIndex;
   modal(t("删除这个配置？","Delete this profile?"),`<p class="hint break">${esc(state.models[deleteIndex].model)} · ${esc(state.models[deleteIndex].base)}</p>`,"deleteNow",t("确认删除","Delete"));
 },
 async deleteNow() {
  await update("delete", {index:deleteIndex});
  await show("models");
 },
 async select(value) {
   const i=value===""?null:Number(value);
   if(i!==null&&!state.models[i].ready){editModel(i);return}
   await update("select",{index:i});
   toast(state.cli||state.opencode?label():t("已保存。运行模型需要本机 Codex CLI。","Saved. Install Codex CLI to run a model."));
 },
 mode: value => update("mode",{mode:value})
};
return {editModel, cancelLookup, modelActions};
})();
