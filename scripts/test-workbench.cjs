// Windows integration test. Run from the repository root with Playwright and Edge.
// node scripts/test-workbench.cjs <path-to-mOne.exe>
// A private local profile and two loopback peers exercise the real desktop worker.
"use strict";
const fs=require('fs'),path=require('path'),{chromium}=require("playwright"),{spawn}=require('child_process'),line=require('readline'),assert=require('assert');
const html=require('./test-desktop.cjs');
const exe=fs.realpathSync(process.argv[2]||'target/debug/mOne.exe');
const temp=fs.realpathSync(require('os').tmpdir());
const root=fs.mkdtempSync(path.join(temp,'mone-workbench-'));
const cfg=path.join(root,'state'),folder=path.join(root,'示例项目 1');
async function run(){
 let b,engine,closed;
 try{
  fs.mkdirSync(folder);fs.mkdirSync(cfg);fs.writeFileSync(path.join(folder,'notice.txt'),'hello\n');
  b=await chromium.launch({channel:'msedge',headless:true,args:['--disable-background-networking']});
  const system=process.env.SystemRoot;
  engine=spawn(exe,['__desktop'],{windowsHide:true,cwd:root,env:{
   SystemRoot:system,WINDIR:system,TEMP:root,TMP:root,COMSPEC:process.env.COMSPEC,
   PATH:path.join(system,'System32'),LOCALAPPDATA:cfg,APPDATA:root,USERPROFILE:root,
   ProgramFiles:root,ProgramData:root,MONE_TEST_KEY:'DoNotForward',MONE_MOCK_PAIR:root,
   FON_STATE_DIR:cfg,FON_LANG:'zh',FON_OPENAI_API_KEY:'',MONE_START_FOLDER:''
  }});
  closed=new Promise(resolve=>engine.once('close',resolve));
  engine.stderr.on('data',x=>console.log(x.toString().slice(-300)));
  await require('node:events').once(engine,'spawn');
  await exercise(b,engine);
 }catch(e){
  const p=b?.contexts()[0]?.pages()[0];
  if(p&&!p.isClosed())await p.screenshot({path:'target/shot-error.png',timeout:3000}).catch(()=>{});
  throw e;
 }finally{
  if(engine){
   engine.stdin.end();
   const timeout=setTimeout(()=>engine.kill(),5000);
   const code=await closed;
   clearTimeout(timeout);
   if(code!==0){console.error('Desktop worker failed to exit cleanly',code);process.exitCode=1}
  }
  await b?.close();
 }
}

async function exercise(b,engine){
const errs=[];
const p=await b.newPage({viewport:{width:1200,height:770},deviceScaleFactor:1});
p.setDefaultTimeout(12000);
p.on('pageerror',e=>{console.log(e.message,e.stack);errs.push(e.message)});
await p.route('**/*',r=>r.abort());
let paired=false;
await p.exposeFunction('send',text=>{
 const req=JSON.parse(text);
 if(['approve','raceStart','lookup','boardFolder'].includes(req.cmd))throw Error('Not allowed in fixtures');
 if(req.cmd==="teamStart"){assert(paired);paired=false}
 engine.stdin.write(text+'\n');
});
line.createInterface({input:engine.stdout}).on('line',r=>{
 try{
  const msg=JSON.parse(r);if(msg.error)console.log(msg.error);
  assert(!r.includes('fixture-profile-secret'), 'The worker exposed profile credentials');
  assert(!msg.data?.cli);
  p.evaluate(m=>window.recv(m),msg).catch(()=>{});
 }catch(e){
  errs.push(e.message);console.error(e);p.close().catch(()=>{});
 }
});
await p.evaluate(()=>{window.chrome.webview={postMessage:window.send,addEventListener:(_,f)=>window.recv=data=>f({data})}});
await p.setContent(html); await p.waitForSelector('#prompt');
const act=async a=>p.locator('[data-act="'+a+'"]:visible').first().click();
const snap=async(name)=>{if(!process.env.MONE_TEST_SHOTS)return;await p.waitForTimeout(400);await p.screenshot({path:'target/shot-'+name+'.png'})};
const ready=()=>p.waitForFunction(()=>!busy&&!dialog.open&&panel.hidden);

const go=async sel=>{await p.locator(sel).first().click();await p.waitForFunction(()=>!busy)};
const scrollModal=async()=>{await p.waitForSelector('dialog[open]');await p.locator('dialog').evaluate(x=>x.scrollTop=x.scrollHeight)};
const startTeam=async()=>{await scrollModal();await act("teamStart");await ready()};
const done=()=>p.waitForFunction(()=>state?.task?.page==="Results",null,{timeout:30000});

const board=async n=>p.waitForFunction(k=>!busy&&!!document.querySelector("#workbench")&&inventory?.copies.length===k,n);
const current=()=>p.evaluate(()=>state.task.copy);
const select=async name=>{await p.click('[data-copy="'+name+'"] .copy-row');await p.waitForFunction(n=>!busy&&state.task.copy===n,name)};
await snap("projects");
await act("boardSample");await board(2);
const original=await p.evaluate(()=>state.task.root),file=path.join(original,"index.html"),initial=fs.readFileSync(file,"utf8");
assert.equal(await current(),"A");
await snap("copies");
await act("boardCompare");await p.waitForSelector(".compare-pane .diff");await snap("compare");
await go('[data-act=boardTab][data-value=delta]');assert((await p.locator('#compareBody').innerText()).includes("湖畔慢游"));
await go('[data-act=boardTab][data-value=pages]');await p.waitForSelector('#previewLeft iframe');
assert.equal(await p.frameLocator('#previewLeft iframe').locator('h1').innerText(),'穿过山谷');
assert.equal(await p.frameLocator('#previewRight iframe').locator('h1').innerText(),'湖畔慢游');
await snap("preview");
await p.locator('#compareFoot button').last().click();await board(2);assert.equal(await current(),"B");
await act("boardSave");await p.fill("#saveTitle","修改前的首页");await act("boardCommit");await board(2);
await act("boardSaves");await p.waitForSelector('#saveList .save-item');assert.equal(await p.locator('#saveList .save-item').count(),4);await snap("saves");
await act("boardLoad");await p.fill("#copyName","lake-v2");await act("boardCreate");await board(3);
assert.equal(await current(),"lake-v2");
assert((await p.evaluate(()=>state.task.patch)).includes("湖畔慢游"));
await act('boardNew');await p.selectOption('#copyFrom','fork');await act("boardCreate");await board(4);
assert((await p.evaluate(()=>state.task.patch)).includes("湖畔慢游"));
await act('boardNew');await p.selectOption('#copyFrom','main');await act("boardCreate");await board(5);
assert.equal(await p.evaluate(()=>state.task.patch),"");
await select('A');await board(5);await act('apply');await scrollModal();await act('cancel');await board(5);
await p.emulateMedia({colorScheme:'dark'});await snap('work-dark');
await p.setViewportSize({width:710,height:510});await snap("work-narrow");
assert(await p.evaluate(()=>main.scrollWidth<=main.clientWidth));await p.setViewportSize({width:1200,height:770});
await act('boardCheck');await ready();await done();await board(5);
assert.equal(fs.readFileSync(file,"utf8"),initial);
await act('new');await ready();await snap('recent');
await p.fill("#prompt",folder);await p.keyboard.press("Enter");await board(1);
assert.equal(await current(),"A");
console.log("PASS project board · compare · static preview · save/load · branch · checks · source unchanged");

// Neither an old conversation nor an unfinished draft should cross copies.
await act("teamManage");await p.waitForSelector("#roster");
const post=async(op,key,body={},status=200,headers={})=>{const rs=await fetch(endpoint+"/"+op,{method:"POST",headers:{Authorization:"Bearer "+key,"Content-Type":"application/json",...headers},body:JSON.stringify(body)});assert.equal(rs.status,status,op);return rs.json()};

let endpoint;
const people=[];
for(const [name,roles] of [["Dale",["build"]],["Kite",["build"]]]){
 await act('teamPair');await p.waitForSelector("#invitation",{state:'attached'});const invite=await p.inputValue("#invitation");
 endpoint=invite.match(/http:\/\/127\.0\.0\.1:\d+/)[0];const key=invite.match(/credential ([a-f0-9]{48})/)[1];
 const {id,token}=await post("join",key,{name,roles});people.push({name,token,id});
 await p.waitForFunction(n=>library.peers.length===n&&!dialog.open&&!busy,people.length);
}
const take=async(token)=>{for(let i=0;i<70;i++){const x=await post("poll",token);if(x.job)return x;await p.waitForTimeout(140)}throw Error('Job timeout')};

await act('hide');await ready();
const assign=async(i,prompt)=>{
 await act("teamAssign");await p.waitForSelector("#teamPrompt");
 await p.selectOption(".agent-choice","peer:"+people[i].id);
 await p.fill("#teamPrompt",prompt);await act("teamReview");await p.waitForSelector("[data-act=teamStart]");
 paired=await p.evaluate(id=>state.team.members.length===1&&state.team.members[0].engine.id===id,people[i].id);assert(paired);
 await startTeam();
 const x=await take(people[i].token);assert(x.prompt.includes(prompt));return x;
};
const respond=(i,x,text)=>post("result",people[i].token,{job:x.job,text});
const a=await assign(0,"FIRST-ONLY");
await act("boardNew");await act("boardCreate");await board(2);
assert.equal(await current(),"B");
const b1=await assign(1,"SECOND-ONLY");
assert(!b1.prompt.includes('FIRST-ONLY'));
assert.notEqual(a.workspace,b1.workspace);
fs.writeFileSync(path.join(a.workspace,"notice.txt"),"alpha\n");
fs.writeFileSync(path.join(b1.workspace,"notice.txt"),"beta\n");
await select("A");await board(2);
assert(await p.evaluate(()=>state.background===1&&state.task.chat.pending.prompt==="FIRST-ONLY"));
await snap('work-pair');
await respond(1,b1,"beta-result");await p.waitForFunction(()=>state.background===0);
assert(await p.evaluate(()=>state.task.chat.pending.prompt==="FIRST-ONLY"&&!state.task.chat.turns.length));
await respond(0,a,"alpha-result");await done();await board(2);
assert((await p.evaluate(()=>state.task.patch)).includes("+alpha"));
await select("B");await board(2);
assert((await p.evaluate(()=>state.task.patch)).includes("+beta"));
assert.equal(await p.evaluate(()=>state.task.chat.turns[0].prompt),"SECOND-ONLY");
await snap("work-after");
await act("boardActivity");await p.waitForSelector(".thread");
await p.evaluate(()=>{draft="test draft";attachments=[{name:"a.txt",text:"local draft"}]});
await act("boardHome");await board(2);
await select("A");await board(2);assert(await p.evaluate(()=>!draft&&!attachments.length));
await select("B");await board(2);assert(await p.evaluate(()=>draft==="test draft"&&attachments.length===1));
await p.evaluate(()=>clearDraft());
const follow=await assign(0,"handoff");
assert(!follow.prompt.includes('beta-result')&&!follow.prompt.includes("FIRST-ONLY"));
assert.equal(fs.readFileSync(path.join(follow.workspace,"notice.txt"),'utf8'),'beta\n');
await respond(0,follow,'handoff-done');await done();await board(2);
assert.equal(await p.evaluate(()=>state.task.chat.turns.length),2);
await act("boardActivity");await p.waitForSelector(".thread");await act("boardHome");await board(2);
console.log("PASS two parallel paired agents, per-copy history, background completion, handoff");

// Hold both replies until the requested stop completes. Changing focus must not
// transfer the job, its cancellation token or its final conversation entry.
const startPair = async tag => {
 if(await current()!=="A"){await select("A");await board(2)}
 const left=await assign(1,tag+"-A");
 await select("B");await board(2);
 const right=await assign(0,tag+"-B");
 assert(await p.evaluate(()=>state.background===1 && state.task.page==="Running"));
 fs.writeFileSync(path.join(left.workspace,"notice.txt"),"discarded-"+tag+"\n");
 fs.writeFileSync(path.join(right.workspace,"notice.txt"),tag+"\n");
 return {left,right};
};
const checkCopy = async (copy,prompt,status,contents,count=2) => {
 if(await current()!==copy)await select(copy);
 await board(count);
 const {turn,work,active}=await p.evaluate(()=>({
  turn:state.task.chat.turns.at(-1), work:state.task.work, active:state.task.chat.pending
 }));
 assert(!active);
 assert.deepEqual([turn.copy,turn.prompt,turn.status],[copy,prompt,status]);
 assert.equal(fs.readFileSync(path.join(work,"notice.txt"),"utf8"),contents+"\n");
};
for(const tag of ["background","foreground"]){
 const {left,right}=await startPair(tag);
 if(tag==="foreground"){
  await select("A");await board(2);
  await act("stop");await done();
  assert.equal(await p.evaluate(()=>state.background),1);
 }else{
  await go('[data-copy="A"] [data-act=boardStop]');
  await p.waitForFunction(()=>!state.background);
  assert.equal(await p.evaluate(()=>state.task.chat.pending.prompt),tag+"-B");
 }
 await post("result",people[1].token,{job:left.job,text:"late reply"},403);
 await respond(0,right,"accepted-"+tag);
 await p.waitForFunction(()=>!state.background && state.task.page==="Results");
 await checkCopy("B",tag+"-B","ok",tag);
 await checkCopy("A",tag+"-A","stopped","alpha");
 assert.equal(fs.readFileSync(path.join(folder,"notice.txt"),"utf8"),"hello\n");
}
console.log("PASS foreground and background stop isolation · stale replies rejected · remaining copy imports its own edits");

// Exercise the model drawer and its private edit state. Never call the service.
const openModels = async () => {
 await act("settings");
 await act("guide");
 await go("#quickStart [data-act=models]");
};
await openModels();
await act("add");
await p.fill("#base", "http://127.0.0.1:1/v1/chat/completions");
await p.fill("#model", "fixture-original");
await p.fill("#secret", "fixture-profile-secret");
await p.uncheck("#remember");
await act("save");
await ready();
assert.equal(await p.evaluate(()=>state.models[0].wire), "chat");
await openModels();
await go('#panel [data-act=edit][data-value="0"]');
assert.equal(await p.inputValue("#secret"), "");
await act("duplicate");
await p.fill("#model", "fixture-copy");
await p.uncheck("#remember");
await act("save");
await ready();
assert.deepEqual(await p.evaluate(()=>state.models.map(m=>m.model)), ["fixture-original","fixture-copy"]);
await openModels();
await go('#panel [data-act=edit][data-value="1"]');
await act("delete");
await act("deleteNow");
await p.waitForFunction(()=>!busy && !dialog.open && state.models.length===1);
assert.equal(await p.evaluate(()=>state.models[0].model), "fixture-original");
assert.equal(await p.evaluate(()=>state.task.chat.turns[0].prompt), "FIRST-ONLY");
console.log("PASS model drawer · edit · duplicate · remove · credentials stay private");
await act("hide");await ready();

// Reuse A and B, and pair three more local fixtures. Avoid waiting for the
// invite panel to refresh while four peers are holding their replies.
for (const name of ["C","D","E"]) {
 const {url,code}=await p.evaluate(()=>rpc("pairInvite",{revision:state.revision}));
 assert.equal(url,endpoint);
 const {id,token}=await post("join",code,{name:"Fixture "+name,roles:["build"]});
 people.push({name,id,token});
}
const submitFixture = async (i,prompt,create=true) => {
 const {id,name}=people[i];
 paired=await p.evaluate(async ({id,name,prompt,create})=>{
  if(create)await switchCopy("boardNew",{name,from:"main"});
  const model="peer:"+id;
  await update("teamReview",{revision:state.revision,prompt,direct:true,
   members:[{model,skill:1}],participants:[model]});
  return state.task.copy===name && state.team.members.length===1 && state.team.members[0].engine.id===id;
 },{id,name,prompt,create});
 assert(paired);
 await startTeam();
};
await startPair("lock");
await submitFixture(2,"hold-C");
const c=await take(people[2].token);
await submitFixture(3,"hold-D");
const d=await take(people[3].token);
assert(c.prompt.includes("hold-C") && d.prompt.includes("hold-D"));
await submitFixture(4,"cancel-E");await board(5);
assert(await p.evaluate(()=>state.task.queued===true && state.background===4 &&
 inventory.workers.length===4 && inventory.workers.every(w=>w.queued===false)));
assert.match(await p.locator('[data-copy="E"] .copy-status').innerText(),/排队中/);
assert.equal((await post("poll",people[4].token)).job,null);
await act("stop");await done();
await checkCopy("E","cancel-E","stopped","hello",5);

// Reuse the cancelled slot and peer. Only the replacement may be delivered
// when C releases its slot. No fixed sleep or timing assumption is needed.
await submitFixture(4,"promote-E",false);await board(5);
assert.equal(await p.evaluate(()=>state.task.queued),true);
assert.equal((await post("poll",people[4].token)).job,null);
await respond(2,c,"finished C");
const e=await take(people[4].token);
assert(e.prompt.includes("promote-E") && !e.prompt.includes("cancel-E"));
await p.waitForFunction(()=>state.task.queued===false && state.background===3);
assert.doesNotMatch(await p.locator('[data-copy="E"] .copy-status').innerText(),/排队中/);
console.log("PASS 4 active peers · fifth queued · cancel without dispatch · replacement promoted");

// Offline lock must revoke all unfinished assignments without importing edits.
await act("safety");await act("lock");await act("lockNow");
await p.waitForFunction(()=>!busy && !state.online && !state.background && state.task.page==="Results");
await checkCopy("E","promote-E","stopped","hello",5);
await checkCopy("D","hold-D","stopped","hello",5);
await checkCopy("C","hold-C","ok","hello",5);
await checkCopy("B","lock-B","stopped","foreground",5);
await checkCopy("A","lock-A","stopped","alpha",5);
assert.equal(await p.locator('[data-act="teamAssign"]').count(),0);
assert.equal(fs.readFileSync(path.join(folder,"notice.txt"),"utf8"),"hello\n");
await act("new");await ready();
await p.locator('.project-tile button[data-act=open]').filter({hasText:"示例项目 1"}).first().click();await board(5);
assert.equal(await p.evaluate(()=>state.task.chat.turns[0].prompt),"FIRST-ONLY");
await checkCopy("A","lock-A","stopped","alpha",5);
await checkCopy("B","lock-B","stopped","foreground",5);
assert(!errs.length);
console.log("PASS offline lock stops all active copies · no pending edits imported · per-copy history survives reopen");
}

run().finally(()=>{
 // Only remove this test's newly-created directory, after both processes exit.
 assert.equal(path.dirname(root),temp);
 assert.equal(fs.realpathSync(root),root);
 fs.rmSync(root,{recursive:true,force:true,maxRetries:3});
}).catch(e=>{console.error(e);process.exitCode=1});
