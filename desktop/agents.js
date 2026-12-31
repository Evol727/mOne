"use strict";

// Remember explicit selections per project for this window. A profile index
// can change when the user edits their models, so keep its identity instead.
const agentPicks=new Map();
const profileTokens=[];
function syncAgentPicks(cmd,fields){
 if(cmd==="delete")profileTokens.splice(fields.index,1);
 if(cmd==="save"&&fields.index!=null&&!fields.duplicate)profileTokens[fields.index]=Symbol();
 const key=projectKey();
 if(key&&agentPicks.has("")){
  agentPicks.set(key,agentPicks.get(""));
  agentPicks.delete("");
 }
}
const teamRoles=["plan","build","review"];
const projectKey=()=>state.task?.root||"";
const defaultAgent=()=>state.selected==null?"login":String(state.selected);
const modelValue=v=>v==="login"?null:v.startsWith("adapter:")?v.slice(8):/^\d+$/.test(v)?Number(v):v;
const currentTab=()=>panel.querySelector(".agent-tabs .chosen")?.dataset.value||"members";

function availableAgents(){
 const entries=[];
 const add=(key,name,source,kind,roles=teamRoles,identity=key)=>{
  entries.push({key,name,source,kind,roles,identity});
 };
 if(state.cli)add("login","Codex",t("ChatGPT 登录","ChatGPT login"),"terminal");
 if(state.cli||state.opencode){
  const engine=state.opencode&&state.mode!=="codex"?"OpenCode":"Codex";
  state.models.forEach((m,i)=>{
   if(!m.ready)return;
   const repeated=state.models.some((p,j)=>i!==j&&p.model===m.model&&p.base===m.base);
   const title=m.model+(repeated?" #"+(i+1):"");
   add(String(i),title,engine+" · "+m.base,"models",teamRoles,profileTokens[i]??=Symbol());
  });
 }
 directAgents(library).forEach(a=>add("cli:"+a.id,a.name,t("本机登录","Local account"),"terminal"));
 library.adapters.names.forEach(n=>add("adapter:"+n,n,t("外部程序","External app"),"code"));
 for(const plugin of library.adapters.plugins||[]){
  if(plugin.enabled)add("plugin:"+plugin.id,plugin.name,t("插件","Plugin")+" · "+plugin.id+" v"+plugin.version,"code",plugin.roles,"plugin:"+plugin.id+":"+plugin.revision);
 }
 for(const p of library.peers){
  const status=!p.allowed.length?t("已暂停","Paused"):!p.live?t("离线","Offline"):t("已配对","Paired");
  add("peer:"+p.id,p.profile.name,[status,p.profile.model,p.id.slice(0,6)].filter(Boolean).join(" · "),"teamManage",p.live?p.allowed:[]);
 }
 return entries;
}
function agentChoices(role){
 return availableAgents().filter(a=>a.roles.includes(role)).map(a=>[a.key,a.name+" · "+a.source]);
}
function selectedAgents(entries=availableAgents()){
 const picks=agentPicks.get(projectKey());
 const live=entries.filter(a=>a.roles.length);
 if(!picks){
  const first=live.find(a=>a.key===defaultAgent())||live.find(a=>!a.key.startsWith("peer:"));
  return first?[first]:[];
 }
 return live.filter(a=>picks.has(a.identity));
}
// Use one writer. Cover every selection, including agents restricted to a
// single role. Prefer a reviewer independent of the writer whenever possible.
function assignTeam(members){
 const can=(a,role)=>a.roles.includes(role);
 const fixed=members.filter(a=>!can(a,"review"));
 if(fixed.length>2)return null;
 const builders=members.filter(a=>can(a,"build")).sort((a,b)=>Number(b.key===defaultAgent())-Number(a.key===defaultAgent()));
 for(const builder of builders){
  const planners=members.filter(a=>can(a,"plan")&&fixed.every(x=>x===builder||x===a));
  const planner=members.length<=2&&planners.includes(builder)?builder:planners.find(a=>a!==builder)||planners[0];
  if(!planner)continue;
  const reviewers=members.filter(a=>a!==planner&&a!==builder);
  if(!reviewers.length){
   const other=[planner,builder].find(a=>can(a,"review"));
   if(!other)continue;
   reviewers.push(other);
  }
  return [planner,builder,...reviewers].map(a=>a.key);
 }
 return null;
}

async function teamHub(tab="members"){
 const key=projectKey();
 if(section!=="teamManage"){
  openPage("teamManage",t("Agent 管理","Agent manager"),`<div class="agent-loading" role="status"><i class="spinner"></i></div>`);
 }
 const frame=panel.querySelector(".panelbody");
 try{
  const info=key?await rpc("teamInfo"):{
   detected:await rpc("discoverAgents"),adapters:{names:[]},peers:[],resources:[]
  };
  if(panel.hidden||!frame.isConnected||key!==projectKey())return;
  library=info;
  syncAgentPicks();
  renderHub(tab);
 }catch(e){
  if(!panel.hidden&&frame.isConnected){
   frame.querySelector(".agent-loading")?.remove();
   fail(e);
  }
 }
}
function renderHub(tab=currentTab()){
 const tabs=[["members",t("参与成员","Members")],["access",t("接入与权限","Connections")],["library",t("技能与记忆","Skills & notes")]];
 if(section!=="teamManage"||!panel.querySelector(".agent-tabs")){
  if(section!=="teamManage")openPage("teamManage",t("Agent 管理","Agent manager"),"");
  panel.querySelector(".panelbody").innerHTML=`<div class="agent-tabs">
   ${tabs.map(([k,label])=>button("teamTab",label,"","",teamValue(k))).join("")}
  </div><div id="agentBody"></div>`;
 }
 const tabsEl=panel.querySelector(".agent-tabs");
 const old=tabsEl.querySelector(".chosen")?.dataset.value;
 for(const b of tabsEl.querySelectorAll("button")){
  const on=b.dataset.value===tab;
  b.classList.toggle("chosen",on);b.setAttribute("aria-pressed",String(on));
 }
 const body=$("#agentBody");
 const scroll=panel.scrollTop;
 body.innerHTML=tab==="members"?rosterView():tab==="access"?connectionsView():projectKey()?teamLibrary():chooseProject();
 if(old&&old!==tab){
  panel.scrollTop=0;
  const dir=tabs.findIndex(([k])=>k===tab)>tabs.findIndex(([k])=>k===old)?1:-1;
  moveIntoPlace(body,dir*8);
 }
 if(tab==="members")bindRoster();
 syncTaskAccess();
 if(!old||old===tab)panel.scrollTop=old?scroll:pageMemory.get("teamManage")?.top||0;
}
function chooseProject(){
 return `<div class="choose-team">${line("folder",t("选择项目","Choose project"),"","folder")}
  ${state.projects.slice(0,3).map(p=>line("teamOpen",p.label,p.path,"folder",false,p.path)).join("")}</div>`;
}
function rosterView(){
 const d=projectKey()?state.task:null;
 const agents=availableAgents();
 return `<div class="member-layout"><div class="member-list">
 <div class="between roster-head">
  <span class="ellipsis" title="${esc(d?.root||"")}">${d?esc(d.label):t("新任务","New task")}</span>
  ${square("teamRefresh","refresh",t("刷新成员","Refresh agents"))}
 </div>
 <div class="between roster-meta"><span id="pickedCount" aria-live="polite"></span>
 ${button("teamToggle","","","micro")}</div>
 <div id="roster">${agents.map(a=>`<label class="agent-pick" title="${esc(a.name+" · "+a.source)}">
  <input class="agent-check" type="checkbox" aria-label="${esc(a.name+" · "+a.source)}" value="${esc(a.key)}" ${a.roles.length&&state.online?"":"disabled"}>
  <span class="agent-icon">${icon(a.kind,18)}</span>
  <span class="agent-title"><b class="ellipsis">${esc(a.name)}</b><small class="ellipsis">${esc(a.source)}</small></span>
 </label>`).join("")||`<p class="sub pad">${t("暂无可用成员","No available agents")}</p>`}</div>
 <div class="between roster-tools">
 ${state.online?button("models",t("模型与 API","Models & API"),"models","micro"):""}
 ${d&&state.online?button("teamPair",t("邀请 Agent","Invite agent"),"plus","micro"):""}
 </div>
 </div>
 <div class="role-preview">
  <h2>${t("分工预览","Role preview")}</h2>
  <ol>${teamRoles.map((role,i)=>`<li>${icon(["book","code","shield"][i],18)}<div><b>${roleLabel(role)}</b><span class="assigned"></span></div></li>`).join("")}</ol>
  <div id="rosterActions" aria-live="polite"></div>
  ${d?"":chooseProject()}
 </div></div>`;
}
function bindRoster(){
 const entries=availableAgents();
 const picks=new Set(selectedAgents(entries).map(a=>a.key));
 const inputs=[...panel.querySelectorAll(".agent-check")];
 for(const input of inputs){
  input.checked=picks.has(input.value)&&!input.disabled;
  input.onchange=()=>sync(true);
 }
 const toggle=panel.querySelector("[data-act=teamToggle]");
 const sync=changed=>{
  const members=entries.filter((_,i)=>inputs[i].checked);
  const count=members.length;
  const available=inputs.filter(input=>!input.disabled).length;
  if(changed)agentPicks.set(projectKey(),new Set(members.map(a=>a.identity)));
  const plan=assignTeam(members);
  $("#pickedCount").closest(".roster-meta").hidden=!available;
  $("#pickedCount").textContent=t("已选 ","Selected ")+count+" / "+available;
  toggle.hidden=!available;
  toggle.textContent=count===available?t("清空","Clear"):t("全选","Select all");
  const names=new Map(members.map(a=>[a.key,a.name]));
  const direct=count===1&&members[0].roles.includes("build");
  const d=projectKey()?state.task:null;
  const review=count>0&&d?.patch&&members.every(a=>a.roles.includes("review"));
  panel.querySelectorAll(".assigned").forEach((target,i)=>{
   const agents=plan?(i===2?plan.slice(2):[plan[i]]):direct&&i===1?[members[0].key]:!direct&&review&&i===2?[...names.keys()]:[];
   const text=agents.map(key=>names.get(key)).join("、")||"—";
   if(target.textContent!==text){
    target.textContent=text;
    target.classList.toggle("filled",agents.length>0);
    if(changed&&agents.length)moveIntoPlace(target,0,3);
   }
  });
  const ready=d&&state.online&&!d.blocked&&["Write","Results"].includes(d.page);
  const detail=!state.online?t("已锁定离线","Offline lock enabled"):!d?"":!ready?t("当前项目暂不可执行任务","Project is not ready"):
   count&&!plan&&!review&&!direct?t("角色权限不足，调整成员或权限后再分配。","Check the selected members’ role permissions."):"";
  $("#rosterActions").innerHTML=`${detail?`<p class="sub pad" role="status">${detail}</p>`:""}
   ${ready&&available?`<div class="actions spread">
   ${direct?button("teamDirect",t("单独指派","Assign task"),"up","secondary",teamValue(esc(members[0].key))):""}
   ${review?button("teamAudit",t("仅审查","Review only"),"shield","secondary"):""}
   ${plan||!direct&&!review?button("teamSetup",t("分配角色","Assign roles"),"team","primary",plan?"":"disabled"):""}
   </div>`:""}`;
 };
 sync(false);
 toggle.onclick=()=>{
  const checked=inputs.some(input=>!input.disabled&&!input.checked);
  for(const input of inputs)input.checked=checked&&!input.disabled;
  sync(true);
 };
}

function connectionsView(){
 const lib=library,project=!!projectKey();
 return `<div class="agent-columns"><section>
 <div class="team-heading between"><h3>${t("接入方式","Connections")}</h3></div>
 ${line("models",t("模型与 API","Models & API"),state.models.filter(m=>m.ready).map(m=>m.model).join(" · ")||t("连接第三方模型","Connect a provider"),"models")}
 ${line("teamAgents",t("本机检测","Local discovery"),[state.cli&&"Codex",state.opencode&&"OpenCode",...directAgents(lib).map(a=>a.name)].filter(Boolean).join(" · "),"terminal")}
 ${project?line("teamAdapters",t("Agent 插件与适配器","Plugins & adapters"),[...(lib.adapters.plugins||[]).map(p=>p.name),...lib.adapters.names].join(" · ")||t("管理本机插件","Manage local plugins"),"code"):""}
 </section><section><div class="team-heading between"><h3>${t("已配对","Paired")} (${lib.peers.length})</h3>
 ${project&&state.online?button("teamPair",t("邀请 Agent","Invite agent"),"plus","micro"):""}</div>
 ${project?lib.peers.map(peerCard).join("")||`<p class="no-entries">${t("暂无配对","No paired agents")}</p>`:chooseProject()}
 ${lib.peers.length?button("teamRefresh",t("刷新状态","Refresh"),"refresh","micro"):""}
 </section></div>`;
}
function teamLibrary(){
 const lib=library;
 const steps=teamRoles.map(roleLabel);
 const notes=shared=>lib.notes.map((n,i)=>!!n.team!==shared?"":`<div class="pair">${line("teamNote",n.title,n.text.slice(0,70),"book",false,i)}
  ${!$("#upload")?"":square("teamAttach","attach",t("添加到本轮","Attach to turn"),teamValue(i))}</div>`).join("");
 const skills=lib.skills.map((s,i)=>line("teamSkill",s.name,i<lib.builtin?t("内置 · ","Built-in · ")+steps[i]:s.description,"code",false,i)).join("");
 const resources=availableAgents().map(a=>{
  const paired=lib.peers.find(p=>"peer:"+p.id===a.key)?.profile;
  const owner=/^\d+$/.test(a.key)?"open":a.key;
  const native=owner==="open"||owner==="login"||owner.startsWith("cli:");
  const names=kind=>paired?paired[kind==="skill"?"skills":"memory"]:native?lib.resources.filter(r=>(r.owner===owner||r.owner==="all")&&r.kind===kind).map(r=>r.title):[];
  const personal=names("skill"),memory=names("memory");
  return personal.length||memory.length?`<details class="peer"><summary>${esc(a.name)} · ${personal.length+memory.length}</summary>
  ${personal.length?`<p class="sub pad">${t("技能","Skills")} · ${esc(personal.join(" / "))}</p>`:""}
  ${memory.length?`<p class="sub pad">${t("记忆","Memory")} · ${esc(memory.join(" / "))}</p>`:""}</details>`:"";
 }).join("");
 return `${crumb(state.task)}
 ${!lib.available?`<div class="hint warn">${t("项目资料库不可用","Project library unavailable")}</div>`:""}
 <div class="agent-columns"><section>
 <div class="team-heading between"><h3>${t("项目记忆","Project memory")} · ${lib.notes.filter(n=>!n.team).length}</h3>${lib.available?button("teamNewNote",t("新增","New"),"plus","micro"):""}</div>
 ${notes(false)||`<p class="no-entries">${t("尚未添加项目记忆","No project notes")}</p>`}
 <div class="team-heading between"><h3>${t("团队记忆","Team memory")} · ${lib.notes.filter(n=>n.team).length}</h3>${lib.available?button("teamNewShared",t("新增","New"),"plus","micro"):""}</div>
 ${notes(true)||`<p class="no-entries">${t("尚未添加团队记忆","No team notes")}</p>`}
 </section><section>
 <div class="team-heading between"><h3>${t("角色技能","Role skills")} · ${lib.skills.length}</h3>${lib.available?button("teamImport",t("导入技能","Import skill"),"plus","micro"):""}</div>
 ${skills}
 ${resources?`<h3>${t("成员资料","Agent resources")}</h3>${resources}`:""}
 </section></div>`;
}
