// Crash a disposable desktop worker with four running peers and one queued.
// Reopen through the bundled web UI. Only loopback and the example plugin run.
"use strict";
const fs=require("node:fs"),path=require("node:path"),assert=require("node:assert/strict");
const {execFileSync,spawn}=require("node:child_process"),{once}=require("node:events");
const {chromium}=require("playwright"),html=require("./test-desktop.cjs");
const exe=fs.realpathSync(process.argv[2]||"target/release/mOne.exe");
const root=fs.mkdtempSync(path.join(fs.realpathSync(require("node:os").tmpdir()),"mone-recovery-"));
const project=path.join(root,"project"),cfg=path.join(root,"state");
const system=process.env.SystemRoot;
for(const dir of [project,cfg])fs.mkdirSync(dir);
fs.writeFileSync(path.join(project,"note.txt"),"source\n");

function start(){
 const proc=spawn(exe,["__desktop"],{cwd:root,windowsHide:true,env:{
  SystemRoot:system,WINDIR:system,PATH:path.join(system,"System32"),COMSPEC:process.env.COMSPEC,
  USERPROFILE:root,TMP:root,TEMP:root,APPDATA:root,LOCALAPPDATA:cfg,ProgramData:root,ProgramFiles:root,
  FON_STATE_DIR:cfg,FON_LANG:"zh",FON_OPENAI_API_KEY:""
 }});
 const closed=once(proc,"close");
 const pending=new Map();
 require("node:readline").createInterface({input:proc.stdout}).on("line",text=>{
  const response=JSON.parse(text);
  pending.get(response.id)?.(response);pending.delete(response.id);
 });
 let n=0;
 const send=req=>new Promise((resolve,reject)=>{
  const timer=setTimeout(()=>reject(Error("No response to "+req.cmd)),20000);
  pending.set(req.id,reply=>{clearTimeout(timer);resolve(reply)});
  proc.stdin.write(JSON.stringify(req)+"\n");
 });
 async function call(cmd,data={}){
  const reply=await send({cmd,...data,id:++n});
  if(reply.error)throw Error(cmd+" "+reply.error);
  return reply.data;
 }
 return {call,send,closed,proc};
}

async function crash(){
 const {proc,call,closed}=start();
 try{
  let state=await call("open",{path:project});
  assert(state.task.recovery.available);
  for(const name of "ABCDE"){
   if(name!=="A")state=await call("boardNew",{name,from:"main",revision:state.revision});
   const {url,code}=await call("pairInvite",{revision:state.revision});
   assert.match(url,/^http:\/\/127\.0\.0\.1:\d+$/);
   const post=async(op,token,data={})=>{
    const r=await fetch(url+"/"+op,{method:"POST",redirect:"error",
     headers:{Authorization:"Bearer "+token,"Content-Type":"application/json"},body:JSON.stringify(data)});
    assert.equal(r.status,200);return r.json();
   };
   const peer=await post("join",code,{name:"Mock "+name,roles:["build"]});
   state=await call("teamReview",{revision:state.revision,prompt:"recover-"+name,direct:true,
    files:[{name:"fixture.txt",text:"attachment-must-not-persist"}],members:[{model:"peer:"+peer.id,skill:1}]});
   state=await call("teamStart",{revision:state.revision});
   assert.equal(state.task.queued,name==="E");
   if(name==="E")assert.equal((await post("poll",peer.token)).job,null);
   else {
    let request;
    for(let i=0;i<80&&!request?.job;i++){
     await new Promise(resolve=>setTimeout(resolve,80));request=await post("poll",peer.token);
    }
    assert(request?.job);assert(request.prompt.includes("attachment-must-not-persist"));
   }
  }
  assert.equal(state.background,4);
 }finally{
  proc.kill();await closed;
 }
 const dir=path.join(cfg,"mone-runs");
 const blob=fs.readFileSync(path.join(dir,fs.readdirSync(dir).find(f=>f.endsWith(".bin"))));
 assert(!blob.includes("recover-"));assert(!blob.includes("attachment-must-not-persist"));
}

async function reopen(){
 const {proc,send,closed}=start();
 let browser;
 try {
  browser=await chromium.launch({channel:"msedge",headless:true,args:["--disable-background-networking"]});
  const p=await browser.newPage({viewport:{width:980,height:720}});
  p.setDefaultTimeout(13000);
  await p.route("**/*",route=>route.abort());
  const errors=[];p.on("pageerror",e=>errors.push(e.message));
  let allowed=false,calls=0;
  await p.exposeFunction("send",async text=>{
   const req=JSON.parse(text);
   assert(!["approve","raceStart","lookup","boardFolder"].includes(req.cmd));
   if(req.cmd==="teamStart"){assert(allowed);allowed=false;calls++}
   const response=await send(req);
   if(response.error)console.error(req.cmd,response.error);
   assert(!JSON.stringify(response).includes("attachment-must-not-persist"));
   await p.evaluate(r=>window.recv(r),response);
  });
  await p.evaluate(()=>{window.chrome.webview={postMessage:window.send,addEventListener:(_,f)=>window.recv=data=>f({data})}});
  await p.setContent(html);await p.waitForSelector("#prompt");
  const click=async(a,suffix="")=>{
   await p.locator('[data-act="'+a+'"]'+suffix+':visible').first().click();
   await p.waitForFunction(()=>!busy);
  };
  await p.fill("#prompt",project);await p.keyboard.press("Enter");await p.waitForSelector(".recovery-bar");
  const items=await p.evaluate(()=>state.task.recovery.items);
  assert.deepEqual(items.map(r=>r.copy),[..."ABCDE"]);
  assert.deepEqual(items.map(r=>r.started),[true,true,true,true,false]);
  assert.deepEqual(items.map(r=>r.step?.[0]),["build","build","build","build",undefined]);
  assert.equal(await p.evaluate(()=>state.background),0);
  await click("tasks");
  assert.match(await p.innerText("#panel [data-act=boardQueue]"),/中断任务 · 5/);
  await click("boardQueue");await click("boardInspect",'[data-value="'+items[4].id+'"]');
  assert.equal(await p.innerText("#interruptedPrompt"),"recover-E");
  await click("boardRecover");
  assert.equal(await p.evaluate(()=>draft),"recover-E");
  assert.equal(await p.evaluate(()=>attachments.length),0);
  assert.equal(calls,0);
  await click("boardQueue");await click("boardInspect");await click("boardClearEntry");await click("boardForget");
  assert.equal(await p.evaluate(()=>state.task.recovery.items.length),4);
  await click("pageBack");
  assert.equal(await p.evaluate(()=>section),"tasks");
  assert.match(await p.innerText("#panel [data-act=boardQueue]"),/中断任务 · 4/);
  await click("home");
  assert(await p.evaluate(()=>panel.hidden&&draft==="recover-E"));
  console.log("PASS forced exit · 4 interrupted · 1 queued · draft restored · no replay · dismiss");
  const work=await p.evaluate(()=>state.task.work);
  fs.writeFileSync(path.join(work,"note.txt"),"changed   \n");
  await click("boardRefresh");
  await click("teamManage");await p.waitForSelector("#roster");
  await click("teamTab",'[data-value="access"]');await click("teamAdapters");
  await click("teamPlugin");
  assert(await p.evaluate(()=>library.adapters.plugins[0].enabled));
  await click("close");await click("teamTab",'[data-value="members"]');
  const check=p.locator('input[value="plugin:diff-review"]');
  if(!(await check.isChecked()))await check.check();
  await click("teamAudit");
  assert.equal(await p.locator(".agent-choice").inputValue(),"plugin:diff-review");
  await click("teamReview");
  assert(await p.evaluate(()=>state.team.members.length===1&&state.team.members[0].engine.plugin.id==="diff-review"&&state.team.members[0].role==="review"));
  allowed=true;
  await p.locator("dialog").evaluate(el=>el.scrollTop=el.scrollHeight);
  await click("teamStart");
  await p.waitForFunction(()=>state.task.page==="Results",null,{timeout:35000});
  const task=await p.evaluate(()=>state.task);
  assert.match(task.chat.turns.at(-1).answer,/Trailing whitespace/);
  assert.equal(task.recovery.items.length,4);
  assert.equal(calls,1);
  assert.equal(fs.readFileSync(path.join(project,"note.txt"),"utf8"),"source\n");
  await click("teamManage");await p.waitForSelector("#roster");
  await click("teamTab",'[data-value="access"]');await click("teamAdapters");await click("teamPlugin");
  assert(!await p.evaluate(()=>library.adapters.plugins[0].enabled));
  assert.deepEqual(errors,[]);
  console.log("PASS bundled example · enable · review only · SHA-256 · actual report · disable");
 }finally{
  proc.stdin.end();const timer=setTimeout(()=>proc.kill(),4000);
  await closed;clearTimeout(timer);await browser?.close();
 }
}

(async()=>{
 execFileSync("pwsh",["-NoProfile","-NonInteractive","-File",path.resolve(__dirname,"../docs/agents/New-DiffReview.ps1"),
   "-Directory",path.join(cfg,"mone-agents")],{windowsHide:true});
 await crash();await reopen();
})().catch(error=>{console.error(error);process.exitCode=1});
