"use strict";

let library=null;
const teamTitle=()=>t("团队协作","Agent team");
const teamValue=(n)=>`data-value="${n}"`;
function activeStep(turn,events){
 const names=turn.team.map(row=>row[0]);
 let active=-1;
 for(const [,step] of events){
  const next=names.indexOf(step,active+1);
  if(next!==-1)active=next;
 }
 return active;
}
function updateTeamSteps(turn,events){
 const flow=$("#liveTeam");
 if(!flow)return;
 const r=state.room;
 const check=turn.team.findIndex(([role,name])=>name==="mOne"&&role===t("离线检查","Offline checks"));
 const active=r?.checking?check:r?.current!=null?r.current+Number(check>=0&&r.current>=check):activeStep(turn,events);
 const paused=r?.members[r.current]?.paused;
 const key=active+"-"+paused;
 if(flow.dataset.active===key)return;
 flow.dataset.active=key;
 [...flow.children].forEach((node,i)=>{
  node.classList.toggle("working",i===active);
  node.classList.toggle("waiting",i>active);
  node.classList.toggle("paused",i===active&&paused);
  node.querySelector(".stage-no").innerHTML=i===active?(paused?"Ⅱ":'<i class="spinner"></i>'):String(i+1).padStart(2,"0");
 });
}
function teamSteps(turn,events){
 const active=activeStep(turn,events),live=turn.status==="running";
 return turn.team.map(([role,name],i)=>{
  const current=live&&i===active;
  return `<div class="${current?"working":i>active&&turn.status!=="ok"?"waiting":""}">
    <span class="stage-no">${current?'<i class="spinner"></i>':String(i+1).padStart(2,"0")}</span>
    <b>${esc(role)}</b><small title="${esc(name)}" class="ellipsis">${esc(name)}</small></div>`;
 }).join("");
}
const directAgents=lib=>(lib?.detected||[]).filter(a=>a.status==="ready");
async function localAgents(){
 const items=await rpc("discoverAgents");
 if(library)library.detected=items;
 const status={ready:t("可分配角色","Selectable"),found:t("需适配器","Adapter needed"),shim:t("仅发现启动脚本","Launcher only"),config:t("仅发现配置目录","Settings folder only"),missing:t("未检测到","Not found"),setup:t("需接入模型","Connect a model")};
 const row=a=>`<div class="agent-row"><div class="between"><b>${esc(a.name)}</b><span class="badge">${status[a.status]}</span></div><div class="sub break">${esc(a.path)}${a.script?"<br>"+esc(a.script):""}</div></div>`;
 const all=items.filter(a=>!(state.cli&&a.id==="codex"));
 if(state.cli)all.unshift({name:"Codex · ChatGPT",path:state.cli,status:"ready"});
 if(state.opencode)all.unshift({name:t("内置 OpenCode","Bundled OpenCode"),path:state.opencode,status:state.models.some(m=>m.ready)?"ready":"setup"});
 const group=(label,keys)=>{
  const rows=all.filter(a=>keys.includes(a.status));
  return rows.length?`<h3>${label} · ${rows.length}</h3>${rows.map(row).join("")}`:"";
 };
 drawer("teamAgents",t("本机 Agent","Local agents"),`<div class="between"><span class="sub">${t("仅检查本机文件，不验证登录","File check only. Login unverified.")}</span>${button("teamAgents",t("重新检测","Rescan"),"search","secondary")}</div>
 ${group(t("团队助手","Team agents"),["ready","setup"])}
 ${group(t("其他程序","Other programs"),["found","shim"])}
 ${group(t("配置目录","Settings folders"),["config"])}

 <details><summary>${t("未检测到","Not found")}</summary><p class="sub">${esc(all.filter(a=>a.status==="missing").map(a=>a.name).join(" · ")||"—")}</p></details>
 <div class="actions">${button("teamConnections",t("返回 Agent 管理","Back to agents"),"back","secondary full")}</div>`,true);
}
function teamEditor(skill,index,turn,shared=false){
 const item=(skill?library.skills:library.notes)[index];
 const fixed=skill&&item&&index<library.builtin;
 const title=skill?item?.name||t("导入角色技能","Import a skill"):item?t("编辑记忆","Edit project note"):t("添加记忆","New project note");
 const hint=skill?t("选择独立的 SKILL.md 或直接粘贴。最多 12 KiB。仅读取说明文字，不加载脚本、链接或其他文件。","Select a self-contained SKILL.md or paste it below. Up to 12 KiB. Only text is imported, without scripts or linked files."):
 t("仅保存在本项目。最多 8 KiB，请去掉密钥和无需保留的内容。","Private to this project. Up to 8 KiB. Remove secrets and unnecessary text.");
 modal(title,`<p class="sub pad">${hint}</p>
  ${skill?fixed?"":`<input type="file" accept=".md" id="skillFile" aria-label="SKILL.md">`:`<input id="noteTitle" maxlength="60" placeholder="${t("记忆标题，例如「接口约定」","Note title, e.g. API conventions")}" aria-label="${t("标题","Title")}">`}
  ${skill?"":`<label class="row pad"><input type="checkbox" id="teamScope" ${item?.team||shared?"checked":""}>${t("团队记忆","Team memory")}</label>`}
  <textarea class="team-text" spellcheck="false" aria-label="${t("内容","Content")}" id="teamText" ${fixed?"readonly":""}></textarea>
  ${item&&!fixed?button("teamDelete",t("删除","Delete"),"trash","danger",teamValue(index)):""}`,fixed?"close":"teamSave",fixed?t("关闭","Close"):t("保存到项目","Save to project"));
 const area=$("#teamText");
 area.dataset.type=skill?"skill":"note";
 if(item)area.dataset.id=index;
 area.value=skill?item?.raw||"---\nname: my-skill\ndescription: \n---\n":item?.text||turn?.answer||"";
 if(skill&&turn)area.value="---\nname: my-skill\ndescription: "+t("从对话整理","From conversation")+"\n---\n"+turn.answer;
 if(!skill)$("#noteTitle").value=item?.title||turn?.prompt.slice(0,45).replace(/\s+/g," ")||"";
 const file=$("#skillFile");
 if(file)file.onchange=async()=>{
  const f=file.files[0];if(!f)return;
  try{
   if(f.size>12288)throw new Error(t("技能文件不能超过 12 KiB","Skill file exceeds 12 KiB"));
   area.value=new TextDecoder("utf-8",{fatal:true}).decode(await f.arrayBuffer());
  }catch(e){fail(e)}
 };
 if(fixed)dialog.querySelector(".actions button").hidden=true;
}
async function saveLibrary(data){
 library=await rpc("teamEdit",{revision:library.revision,...data});
 state.revision=library.revision;
 dialog.close();renderHub("library");toast(t("已保存","Saved"));
}
function teamAdapters(){
 const a=library.adapters;
 const plugins=(a.plugins||[]).map(p=>`<article class="member-info">
 <div class="between"><strong class="break">${esc(p.name)} · v${esc(p.version)}</strong>
 ${button("teamPlugin",p.enabled?t("停用","Disable"):t("启用","Enable"),"",p.enabled?"secondary":"primary",teamValue(esc(p.id)))}</div>
 <div class="sub break">${esc(p.id)} · ${p.roles.map(roleLabel).join(" / ")}</div>
 <details><summary>SHA-256</summary><div class="sub break">${esc(p.digest)}</div></details></article>`).join("");
 modal(t("Agent 插件与适配器","Plugins & adapters"),`<div class="between"><h3>${t("本机插件","Local plugins")}</h3>${button("teamRescan",t("重新检测","Refresh"),"refresh","micro")}</div>
 ${plugins}
 ${a.invalid?.length?`<p class="hint bad break">${t("插件目录或清单无效","Invalid plugin folder or manifest")} · ${esc(a.invalid.join(", "))}</p>`:""}
 <p class="hint">${t("将含 agent.json 和 agent.exe 的插件文件夹放入下方目录，再点「重新检测」。","Place a plugin folder with agent.json and agent.exe here, then refresh.")}</p>
 <pre>${esc(a.path||t("设置目录不可用","Settings unavailable"))}</pre>
 ${a.names.length?`<p class="break">${t("独立适配器","Standalone adapters")} · ${esc(a.names.join(", "))}</p>`:""}
 <p class="hint warn">${t("外部程序以当前用户权限运行，可能访问本机文件或联网。请只安装可信程序。安装说明与示例在安装目录 docs/agent-adapters.zh-CN.md。","External programs run as your user and can access files or networks. Only install trusted programs. See docs/agent-adapters.zh-CN.md in the installation folder.")}</p>`,"close",t("知道了","Got it"));
 dialog.querySelector(".actions button").hidden=true;
}

const roleLabel=role=>({plan:t("规划","Plan"),build:t("实现","Build"),review:t("审查","Review")})[role];
function peerCard({id,live,allowed,profile:p}){
 const tags=[[t("工具","Tools"),p.tools],[t("技能","Skills"),p.skills],[t("记忆","Memory"),p.memory]];
 return `<details class="peer"><summary>${esc(p.name)} · ${esc(p.model||id)} <span class="badge">${!allowed.length?t("暂停","Paused"):live?t("在线","Online"):t("离线","Offline")}</span></summary>
 <dl><dt>ID</dt><dd>${id}</dd>${tags.filter(([,v])=>v.length).map(([k,v])=>`<dt>${k}</dt><dd class="break">${esc(v.join(" · "))}</dd>`).join("")}</dl>
 <div class="row rights">${p.roles.map(r=>`<label class="row"><input type="checkbox" value="${r}" ${allowed.includes(r)?"checked":""}>${roleLabel(r)}</label>`).join("")}
 ${button("teamRoles",t("保存权限","Save roles"),"check","micro",teamValue(id))}</div>
 <div class="actions">${button("teamRemove",t("断开","Disconnect"),"close","micro",teamValue(id))}
 ${live&&allowed.includes("build")?button("teamDirect",t("单独指派","Assign task"),"up","secondary",teamValue("peer:"+id)):""}</div></details>`;
}
async function invitePeer(){
 const revision=state.revision;
 const {url,code}=await rpc("pairInvite",{revision});
 const instruction=`Join my mOne project on this computer for this session. Use a local HTTP client (no browser, proxy or redirects). Base URL ${url}. All requests POST JSON with Content-Length and Authorization: Bearer <credential>.
1. POST /join once with invitation credential ${code} and your actual profile. Example {"name":"My Agent","model":"","roles":["plan","build","review"],"tools":[],"skills":[],"memory":[]}. Keep only supported roles. List shareable names only (32 per list, 64 characters per name). Never send credentials or private memory contents in the profile. Keep the returned token private in memory for the following requests.
2. POST /poll with {} using that token every 3 seconds while connected. Wait if job is null. Stop on disconnection or HTTP 403. If unable to poll, tell me.
3. For each job use only the supplied temporary workspace, obey readOnly and role, follow prompt and use the selected local skill and memory by name. Respect your existing permissions. Never disclose credentials. For review start with APPROVE or CHANGES_REQUESTED on its own line.
4. POST /result using the token with {"job":"<job id>","text":"<answer>"} (max 12000 characters), then keep polling.`;
 modal(t("邀请本机 Agent","Invite a local agent"),`<p class="pad">${t("将邀请复制到可信助手的对话中。单次有效，10 分钟后过期。","Paste into a trusted agent’s chat. Single use, valid for 10 minutes.")}</p>
 <details class="pad"><summary>${t("查看邀请内容","View invitation")}</summary><textarea readonly id="invitation" aria-label="Invitation" spellcheck="false">${esc(instruction)}</textarea></details>
 <p class="sub pad">${t("助手需支持本机 HTTP 轮询。关闭窗口会撤销未使用的邀请。","Requires local HTTP polling. Closing cancels the unused invitation.")}</p>
 <p id="pairState" class="row"><i class="spinner"></i>${t("等待连接","Waiting for connection")}</p>`,"teamCopy",t("复制邀请","Copy invitation"),"teamRevoke");
 const area=$("#invitation");
 const watch=async()=>{
  if(!area.isConnected||!dialog.open)return;
  try{
   const info=await rpc("pairList",{revision});
   if(!area.isConnected||!dialog.open)return;
   if(info.waiting){setTimeout(watch,1300);return}
   const member=info.members.find(p=>!library.peers.some(old=>old.id===p.id));
   library.peers=info.members;dialog.close();renderHub("access");
   toast(member?member.profile.name+t(" 已连接"," connected"):t("邀请已过期","Invitation expired"));
  }catch(e){if(area.isConnected)fail(e)}
 };
 setTimeout(watch,1000);
}
function capabilityOptions(input){
 const key=input.value,peer=library.peers.find(p=>"peer:"+p.id===key)?.profile;
 const local=key==="login"||key.startsWith("cli:")||/^\d+$/.test(key);
 const owner=/^\d+$/.test(key)?"open":key;
 const select=(kind,title)=>{
  const items=peer?peer[kind==="skill"?"skills":"memory"].map(n=>[n,n]):
    local?library.resources.filter(r=>r.kind===kind&&(r.owner===owner||r.owner==="all")).map(r=>[r.id,r.title]):[];
  if(!items.length)return "";
  return `<select class="own-${kind}" aria-label="${title}"><option value="">${title}</option>${items.map(([v,label])=>`<option value="${esc(v)}">${esc(label)}</option>`).join("")}</select>`;
 };
 input.parentElement.nextElementSibling.innerHTML=select("skill",t("个人技能（可选）","Agent skill (optional)"))+select("memory",t("个人记忆（可选）","Agent memory (optional)"));
}

function teamSetup(only,direct=false,target="",task=draft){
 if(reading)throw new Error(t("请等待附件读取完成","Wait for attachments"));
 const names=[t("规划","Plan"),t("实现","Build"),t("审查","Review")];
 const members=direct?null:selectedAgents();
 const one=direct?selectedAgents().find(a=>a.roles.includes("build")):null;
 const assignment=only?members.map(a=>a.key):direct?[target||one?.key||defaultAgent()]:assignTeam(members);
 if(!assignment?.length)throw new Error(t("请检查成员和角色权限","Check members and their roles"));
 const selection=(items,pick)=>items.map(([v,k])=>`<option value="${esc(v)}" ${v===pick?"selected":""}>${esc(k)}</option>`).join("");
 const roles=assignment.map((key,index)=>{
  const i=only?2:direct?1:Math.min(index,2),role=teamRoles[i];
  const options=agentChoices(role).filter(([k])=>direct?(!target||k===target):members.some(a=>a.key===k));
  if(!options.length)throw new Error(t("缺少可用成员","Missing member"));
  const title=i===2&&assignment.length>(only?1:3)?names[i]+" "+(index+(only?1:-1)):names[i];
  return `<div class="role-line"><b>${title}</b>
  <select class="agent-choice" data-role="${role}" aria-label="${title} Agent">${selection(options,key)}</select>
  <select class="skill-choice" aria-label="${title} Skill">${selection(library.skills.map((s,n)=>[String(n),s.name]),String(i))}</select></div><div class="cap-options"></div>`
 }).join("");
 const memory=library.notes.map((n,i)=>`<label class="row"><input class="team-memory" type="checkbox" value="${i}"><span class="ellipsis">${n.team?t("团队 · ","Team · "):""}${esc(n.title)}</span></label>`).join("");
 const d=state.task;
 modal(only?t("独立审查","Independent review"):direct?t("单独指派","Assign task"):teamTitle(),`<p class="sub pad">${esc(d.label)} · ${t("副本 ","Copy ")}${esc(d.copy)}</p>
 <div class="role-line sub"><span>${t("角色","Role")}</span><span>Agent</span><span>${t("技能","Skill")}</span></div>${roles}

 ${only||direct?"":`<label class="retry-choice">${t("自动返工与复审","Repair & re-review")}
 <select id="repairs"><option value="0">${t("关闭","Off")}</option><option value="1">${t("最多 1 次","Once")}</option><option value="2">${t("最多 2 次","Twice")}</option></select></label>`}
 <div id="teamAssignmentWarning" role="status" class="hint warn" hidden></div>
 <label class="field" for="teamPrompt">${direct?t("交给这位 Agent 的任务","Assignment"):t("本轮需求","Shared task")}</label>
 <textarea id="teamPrompt" class="team-text" maxlength="8000" placeholder="${t("输入任务…","Describe task…")}"></textarea>
 ${attachments.length?`<div class="attachments">${chips(attachments.map(f=>f.name))}</div>`:""}
 ${memory?`<h3>${t("附带记忆","Include notes")}</h3><div class="note-grid">${memory}</div>`:""}
 ${d.chat.context?`<label class="row"><input type="checkbox" id="teamHistory">${direct?t("交接最近 ","Share the last "):t("向所有角色附带最近 ","Include the last ")}${d.chat.context}${direct?t(" 轮对话"," turns"):t(" 轮对话"," turns for all roles")}</label>`:""}
 <p class="sub pad">${t("最多调用 ","Up to ")}<b id="callCount">${assignment.length}</b>${t(" 次 Agent，可能产生费用。"," agent turns. Charges may apply.")}</p>`,"teamReview",t("核对任务","Review task"));
 const area=$("#teamPrompt");
 if($("#repairs"))$("#repairs").onchange=e=>$("#callCount").textContent=assignment.length+(assignment.length-1)*Number(e.target.value);
 const fields=[...dialog.querySelectorAll(".agent-choice")];
 const validate=()=>{
  const missing=members?.filter(a=>!fields.some(f=>f.value===a.key))||[];
  const reviewers=fields.filter(f=>f.dataset.role==="review").map(f=>f.value);
  const warning=$("#teamAssignmentWarning");
  warning.textContent=missing.length?t("还未分配角色 · ","Unassigned · ")+missing.map(a=>a.name).join("、"):
   new Set(reviewers).size!==reviewers.length?t("请为每个审查角色选择不同成员","Select different reviewers"):"";
  warning.hidden=!warning.textContent;
  dialog.querySelector("[data-act=teamReview]").disabled=!warning.hidden;
 };
 for(const input of fields){
  input.onchange=()=>{capabilityOptions(input);validate()};
  capabilityOptions(input);
 }
 validate();
 if(members)area.dataset.participants=JSON.stringify(members.map(a=>modelValue(a.key)));
 area.dataset.direct=direct?"1":"0";
 area.dataset.only=only?"1":"0";
 area.value=only?t("审查当前全部待写回改动，指出具体问题和修复建议。","Review all pending edits and propose specific fixes."):task;
 area.focus({preventScroll:true});
}
function teamConsent(){
 const r=state.team,d=state.task,only=r.members[0].role==="review",direct=r.members[0].role==="build";
 if(r.demo){
  const chain=[t("规划","Plan"),t("实现","Build"),t("审查","Review"),t("返工","Repair"),t("复审","Re-review")];
  modal(t("团队协作演示","Offline team demo"),`<p class="pad">${t("把包邮门槛从 60 元改为 50 元。刚好 50 元的订单也要包邮。","Lower free shipping from 60 to 50, including orders of exactly 50.")}</p>
   <div class="demo-flow">${chain.map(esc).join(icon("right",13))}</div>
   <p class="sub pad">${t("临时项目 · 离线脚本 · 仅检查源码","Temporary project · Offline scripts · Source checks only")}</p>`,
   "teamStart",t("开始演示","Start demo"),"teamCancel");
  return;
 }
 const external=r.members.some(m=>m.engine.external);
 const cards=r.members.map(m=>{
  const a=m.engine;
  return `<article class="member-info"><div class="between"><strong>${esc(m.label)} · ${esc(a.name)}</strong><span class="badge">${esc(m.skill)}</span></div>
   ${a.plugin?`<div class="break sub">${t("插件","Plugin")} · ${esc(a.plugin.id)} · v${esc(a.plugin.version)}</div>`:""}
   ${a.paired?`<div class="break sub">${esc([t("本机配对","Local peer"),a.id,a.model,...a.tools].filter(Boolean).join(" · "))}</div>
   <div class="break">${esc([a.ownSkill&&t("个人技能 · ","Agent skill · ")+a.ownSkill,a.ownMemory&&t("个人记忆 · ","Agent memory · ")+a.ownMemory].filter(Boolean).join(" / "))}</div>`:`<div class="break sub">${esc(a.path)}${a.script?"<br>"+esc(a.script[0])+"<br>SHA-256 · "+esc(a.script[1]):""}${a.cli?"<br>"+t("使用助手自己的账号及服务设置","Uses the CLI’s own account and service settings"):""}\n${esc(a.external?"SHA-256 · "+a.digest:a.endpoint?a.wire+" · "+a.endpoint:"OpenAI · ChatGPT")}</div>`}
   <div class="break">${esc(m.instructions)}</div></article>`;
 }).join("");
 const action=t("允许本轮协作","Approve this run");
 modal(t("核对团队任务","Review team run"),`<dl><dt>${t("项目","Project")}</dt><dd>${esc(d.root)}</dd>
  <dt>${t("副本","Copy")}</dt><dd>${esc(d.copy)}</dd><dt>${t("离线检查","Check")}</dt><dd>${esc(r.check)}</dd>
  <dt>${t("调用上限","Agent turns")}</dt><dd>${r.maxCalls}</dd></dl>
  <p class="hint warn">${direct?t("所选成员将收到本轮需求和可编辑的临时副本，完成后运行本地检查。","The member gets this task and an editable temporary copy. Local checks follow."):only?t("审查者接收本轮需求、当前副本、完整待写回差异和检查结论，不导入审查者的修改。","The reviewer receives the task, current copy, full pending diff and check status. Its edits are discarded."):
  t("所有成员都能读取副本与需求。规划交给实现者和审查者。各审查者独立接收实现摘要、检查结论和完整差异（含此前改动）。只导入实现者的修改。","All members receive the task and can read the copy. The plan goes to the builder and reviewers. Each reviewer also gets the implementation summary, check status and full diff including prior edits. Only the builder imports changes.")} ${t("本机工具可在 mOne 沙箱外运行。代码和工具输出可能发往各服务，每轮可产生多次请求和费用。","Local tools run outside the mOne sandbox. Providers may receive code and tool output. Each turn may incur multiple charges.")}</p>
  ${r.members.some(m=>m.engine.paired)?`<p class="hint warn">${t("配对身份与能力由助手自报，仅向可信助手发送。回复可能进入交接和会话记录。停止接收后，外部程序仍可能运行。","Paired agents self-report their identity and capabilities. Trust them before sending. Replies may enter handoffs and history. External processes may keep running after cancellation.")}</p>`:""}
  ${external?`<p class="hint bad">${t("外部助手和适配器以当前用户权限运行，可访问电脑、账号和网络。请核对程序路径及摘要，仅运行你信任的程序。","External executables run as your user with access to files, accounts and networks. Verify paths and hashes. Run only trusted programs.")}</p>`:""}
  ${r.repairs?`<p class="hint warn"><b>${t("最多返工 ","Repair passes · ")}${r.repairs}${t(" 次","")}</b><br>${t("明确要求修改时，会把修改意见发给实现者，并重新检查、交给全部审查者复审。每次调用可能产生多笔费用。","Requested changes go to the builder, followed by checks and a fresh pass by all reviewers. Each turn may incur multiple charges.")}</p>`:""}
  ${cards}<strong>${t("共同需求与所选资料","Shared task and selected context")}</strong><pre>${esc(r.request)}</pre>
  ${d.patch?`<details><summary>${t("当前待写回差异","Current pending diff")}</summary>${diff(d.patch)}</details>`:""}`,
  "teamStart",action,"teamCancel");
 reviewGate("teamStart",action);
}
async function teamAction(action,value){
 const revision=state.revision;
 switch(action){
  case "teamOpen":{const tab=currentTab();await openProject(value);void teamHub(tab);return}
  case "teamManage":case "teamHub":if(section==="teamManage"){hide();return}void teamHub();return;
  case "teamTab":if(currentTab()!==value)renderHub(value);return;
  case "teamConnections":if(section==="teamManage")renderHub("access");else await teamHub("access");return;
  case "teamDemo":await update("teamDemo",{revision});clearDraft();return;
  case "teamRoles":{
   const roles=[...panel.querySelector(`[data-act="teamRoles"][data-value="${value}"]`).parentElement.querySelectorAll("input:checked")].map(input=>input.value);
   library.peers=(await rpc("pairRoles",{revision,peer:value,roles})).members;
   renderHub();panel.querySelector(`[data-act="teamRoles"][data-value="${value}"]`).closest("details").open=true;
   toast(roles.length?t("已保存权限","Roles saved"):t("已暂停","Paused"));return;
  }
  case "teamAssign":{
   library=await rpc("teamInfo");
   if(agentChoices("build").length)teamSetup(false,true);else renderHub("access");
   return;
  }
  case "teamRefresh":await teamHub(currentTab());return;
  case "teamPair":await invitePeer();return;
  case "teamCopy":await copyText($("#invitation").value);$("#pairState").textContent=t("已复制，等待连接…","Copied. Waiting for connection…");return;
  case "teamRevoke":case "teamRemove":{
   const data=await rpc("pairRemove",{revision,peer:action==="teamRemove"?value:""});
   library.peers=data.members;dialog.close();renderHub();return;
  }
  case "teamDirect":teamSetup(false,true,value);return;
  case "teamSetup":case "teamAudit":teamSetup(action==="teamAudit");return;
  case "teamAgents":await localAgents();return;
  case "teamAdapters":teamAdapters();return;
  case "teamRescan":case "teamPlugin":{
   if(action==="teamRescan")library=await rpc("teamInfo");
   else {
    const plugin=library.adapters.plugins.find(p=>p.id===value);
    if(!plugin)return;
    library=await rpc("pluginAccess",{revision,plugin:value,manifest:plugin.revision,enabled:!plugin.enabled});
    state.revision=library.revision;
    if(plugin.enabled)agentPicks.get(projectKey())?.delete("plugin:"+value+":"+plugin.revision);
   }
   renderHub("access");teamAdapters();return;
  }
  case "teamNewShared":case "teamNewNote":teamEditor(false,undefined,undefined,action==="teamNewShared");return;
  case "teamNote":teamEditor(false,Number(value));return;
  case "teamLearn":case "teamRemember":library=await rpc("teamInfo");teamEditor(action==="teamLearn",undefined,state.task.chat.turns[Number(value)]);return;
  case "teamImport":teamEditor(true);return;
  case "teamSkill":teamEditor(true,Number(value));return;
  case "teamAttach":{
   const note=library.notes[Number(value)];hide();
   await addFiles([new File([note.title+"\n"+note.text],"memory-"+(Number(value)+1)+".txt")]);return;
  }
  case "teamSave":{
   const area=$("#teamText");
   await saveLibrary({action:area.dataset.type,index:area.dataset.id===undefined?null:Number(area.dataset.id),team:!!$("#teamScope")?.checked,title:$("#noteTitle")?.value,text:area.value});return;
  }
  case "teamDelete":{
   const skill=$("#teamText").dataset.type==="skill";
   modal(t("确认删除？","Delete this item?"),`<p class="hint warn">${t("将从本项目资料库移除，已发送内容与现有会话不受影响。","Removes this library item. Existing conversations and prior requests are unchanged.")}</p>`,"teamDeleteNow",t("删除","Delete"));
   const btn=$("[data-act=teamDeleteNow]");btn.dataset.value=(skill?"removeSkill":"forget")+":"+value;return;
  }
  case "teamDeleteNow":{
   const [op,i]=value.split(":");await saveLibrary({action:op,index:Number(i)});return;
  }
  case "teamReview":{
   const area=$("#teamPrompt"),prompt=area.value.trim(),reviewOnly=area.dataset.only==="1";
   if(!prompt){area.focus();throw new Error(t("请输入需求","Enter a task"))}
   const members=[...dialog.querySelectorAll(".agent-choice")].map(input=>{
    const v=input.value;
    const caps=input.parentElement.nextElementSibling;
    const chosen=kind=>caps.querySelector(".own-"+kind)?.value||null;
    const ownSkill=chosen("skill"),ownMemory=chosen("memory"),paired=v.startsWith("peer:");
    const options=paired?{ownSkill,ownMemory}:{resources:[ownSkill,ownMemory].filter(Boolean)};
    return {...options,model:modelValue(v),skill:Number(input.parentElement.querySelector(".skill-choice").value)};
   });
   const memory=[...dialog.querySelectorAll(".team-memory:checked")].map(input=>Number(input.value));
   const participants=area.dataset.participants?JSON.parse(area.dataset.participants):[members[0].model];
   if(!reviewOnly)draft=prompt;
   await update("teamReview",{revision:library.revision,prompt,reviewOnly,repairs:Number($("#repairs")?.value||0),direct:area.dataset.direct==="1",members,participants,memory,context:!!$("#teamHistory")?.checked,files:attachments});return;
  }
  case "teamStart":await update("teamStart",{revision});clearDraft();library=null;return;
  case "teamCancel":await update("teamCancel",{revision});return;
 }
}

function roomMessage(m){
 const kind=m.kind;
 if(kind==="check"||kind==="system"){
  return `<div class="room-event">${icon(kind==="check"?"shield":"refresh",15)}${esc(m.text)}</div>`;
 }
 if(kind==="user")return `<div class="question extra"><b>${esc(m.role)}</b><div class="break">${esc(m.text)}</div></div>`;
 const symbol=kind==="plan"?"book":kind==="build"?"code":"shield";
 const title=m.round? t("第 ","Pass ")+(1+m.round)+t(" 轮",""):"";
 return `<div class="room-message ${esc(kind)}">
  <span class="avatar">${icon(symbol,17)}</span>
  <div class="room-body"><div class="row speaker"><b class="ellipsis">${esc(m.name)}</b><span>${esc(m.role)}</span>
   <small>${title}</small><time>${duration(m.ms)}</time></div>
   <div class="answer">${markdown(m.text)}</div></div></div>`;
}
function roomFeed(turn,live){
 const messages=live?state.room?.messages:turn.messages;
 if(!messages||(!live&&!messages.length))return "";
 return `<div class="room-feed" ${live?'id="roomFeed" role="log"':""}>${messages.map(roomMessage).join("")}</div>`;
}
function roomDock(){
 return `<div id="roomControls"></div><div class="between">
  <span class="sub ellipsis" id="roomStatus"></span>
  ${button("stop",t("停止任务","Stop task"),"stop","danger")}</div>`;
}
function syncRoom(){
 const r=state.room,box=$("#roomControls");
 if(!r||!box)return false;
 const active=r.members[r.current];
 const key=JSON.stringify([r.current,r.checking,r.round,r.messages.length,r.members,state.task.stopping,state.task.queued]);
 if(box.dataset.key===key)return false;
 box.dataset.key=key;
 const feed=$("#roomFeed");
 if(feed){
  for(let i=feed.childElementCount;i<r.messages.length;i++)feed.insertAdjacentHTML("beforeend",roomMessage(r.messages[i]));
 }
 const choices=r.members.map((m,i)=>m.pending?`<div class="waiter"><span class="ellipsis">${esc(m.name)} · ${esc(m.role)}</span>
 ${!r.demo?button("roomWrite",t("@ 追加","@ Note"),"","micro",teamValue(i)):""}
 ${button("roomPause",m.paused?t("继续","Resume"):t("暂停","Pause"),"",m.paused?"micro chosen":"micro",teamValue(i))}</div>`:"").join("");
 box.innerHTML=state.task.stopping||!choices?"":`<div class="waiters">${choices}</div>`;
 $("#roomStatus").textContent=choices&&!state.task.stopping?t("待执行 · "+r.members.filter(m=>m.pending).length,"Waiting · "+r.members.filter(m=>m.pending).length):"";
 $("#activity").textContent=state.task.stopping?t("正在停止…","Stopping…"):
  state.task.queued?t("排队中","Queued"):
  [r.round?t("返工 ","Repair ")+r.round:"",r.checking?t("离线检查","Offline checks"):active?active.name+" · "+active.role:t("正在交接","Handing off"),active?.paused?t("已暂停","Paused"):""].filter(Boolean).join(" · ");
 return true;
}

async function roomAction(action,value){
 const r=state.room;
 if(action==="roomPost"||action==="roomCancel"){
  const area=$("#roomNote"),text=area.value.trim(),data=area.dataset;
  const step={revision:Number(data.revision),slot:Number(data.slot),round:Number(data.round)};
  if(action==="roomPost"){
   if(!text){area.focus();return}
   await rpc(action,{...step,text});
  }
  dialog.close();
  if(data.resume==="true"&&r&&r.round===step.round&&r.members[step.slot]?.pending){
   await rpc("roomPause",{...step,paused:false});
  }
  return;
 }
 const slot=Number(value),member=r?.members[slot];
 if(!member?.pending)throw new Error(t("此步骤已开始","This step already started"));
 const step={revision:state.revision,slot,round:r.round};
 const resume=!member.paused;
 if(action==="roomPause"||resume){
  await rpc("roomPause",{...step,paused:resume});
  if(state.room===r){member.paused=resume;syncRoom();updateTeamSteps(state.task.chat.pending,state.task.events)}
  if(action==="roomPause")return;
 }
 modal("@"+member.name+" · "+member.role,`<textarea id="roomNote" class="team-text" maxlength="1500" placeholder="${t("补充本步骤的要求…","Add instructions for this step…")}"></textarea>
 <p class="sub">${t("这一步已暂停，最长 15 分钟。补充内容将发给该成员，回复可能进入交接和历史。","Paused for up to 15 min. This member receives your note. Replies may enter handoffs and history.")}</p>`,"roomPost",resume?t("发送并继续","Send & resume"):t("确认追加","Send note"),"roomCancel");
 Object.assign($("#roomNote").dataset,{...step,resume});
 $("#roomNote").focus();
}
