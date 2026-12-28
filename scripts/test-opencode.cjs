// Windows smoke test. Usage: node scripts/test-opencode.cjs <path to packaged mOne.exe>
// Uses real bundled OpenCode, a private Windows profile and a loopback fixture.
// There is no Codex, Git or Node on the desktop engine's PATH.
"use strict";
const fs = require("node:fs"), path = require("node:path"), http = require("node:http");
const assert = require("node:assert/strict"), {spawn} = require("node:child_process");
const {createInterface} = require("node:readline"), {once} = require("node:events");
const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
const exe = path.resolve(process.argv[2]);
const root = fs.mkdtempSync(path.join(require("node:os").tmpdir(), "mOne QA-"));
function folder(name) {
    const p = path.join(root, name);
    fs.mkdirSync(p);
    return p;
}
const home = folder("home"), system = process.env.SystemRoot;
const env = { SystemRoot:system, WINDIR:system, PATH:path.join(system,"System32"), COMSPEC:process.env.COMSPEC,
    TEMP:folder("tmp"), TMP:path.join(root,"tmp"), USERPROFILE:home, HOME:home, APPDATA:folder("roaming"),
    LOCALAPPDATA:folder("local"), FON_STATE_DIR:folder("settings"), FON_LANG:"zh" };
const key = "local-fixture-pass-927";
let scenario, requests = [], pending = [], failure;
function chat(res,b,content,call,args) {
    const delta = call ? {role:"assistant",tool_calls:[{index:0,id:"file"+b.messages.length,type:"function",
        function:{name:call,arguments:JSON.stringify(args||{path:"new.txt",content:b.model+"\n"})}}]} : {role:"assistant",content};
    const chunk=(delta,finish_reason)=>({id:"chatcmpl-1",object:"chat.completion.chunk",model:b.model,created:42,
        choices:[{index:0,delta,finish_reason}]});
    res.end([chunk(delta,null),chunk({},call?"tool_calls":"stop")].map(x=>"data: "+JSON.stringify(x)+"\n\n").join("")+"data: [DONE]\n\n");
}
function complete(res,b,kind) {
    const event = (type,props) => res.write("event: "+type+"\ndata: "+JSON.stringify({type,...props})+"\n\n");
    if (kind==="messages") {
        event("message_start",{message:{id:"msg_1",type:"message",role:"assistant",content:[],model:b.model,stop_reason:null,stop_sequence:null,usage:{input_tokens:3,output_tokens:0}}});
        event("content_block_start",{index:0,content_block:{type:"text",text:""}});
        event("content_block_delta",{index:0,delta:{type:"text_delta",text:"messages-ok"}});
        event("content_block_stop",{index:0});
        event("message_delta",{delta:{stop_reason:"end_turn",stop_sequence:null},usage:{output_tokens:2}});
        event("message_stop",{});
    } else {
        const response={id:"resp_r",object:"response",model:b.model,created_at:1,status:"in_progress",output:[]};
        const item={id:"msg_1",type:"message",role:"assistant",status:"completed",content:[{type:"output_text",text:"responses-ok",annotations:[]}]};
        event("response.created",{response});
        event("response.output_item.added",{output_index:0,item:{...item,status:"in_progress",content:[]}});
        const ref={item_id:item.id,output_index:0,content_index:0};
        event("response.content_part.added",{...ref,part:{...item.content[0],text:""}});
        event("response.output_text.delta",{...ref,delta:"responses-ok"});
        event("response.output_text.done",{...ref,text:"responses-ok"});
        event("response.content_part.done",{...ref,part:item.content[0]});
        event("response.output_item.done",{output_index:0,item});
        event("response.completed",{response:{...response,status:"completed",output:[item],usage:{input_tokens:2,output_tokens:1,total_tokens:3}}});
    }
    res.end();
}
const api = http.createServer(async(req,res)=>{
    try {
        let raw="";
        for await (const chunk of req) raw+=chunk;
        const b=JSON.parse(raw), n=requests.push(b);
        const kind=scenario==="messages"||scenario==="responses"?scenario:"chat/completions";
        assert.equal(req.url,"/v1/"+kind);
        assert.equal(req.method,"POST");
        if (kind==="messages") assert.equal(req.headers["x-api-key"],key);
        else assert.equal(req.headers.authorization,"Bearer "+key);
        assert(!raw.includes(key) && !raw.includes("fixture-private-data"));
        assert.equal(b.stream,true);
        assert(["lab/alpha","lab/beta"].includes(b.model));
        const names=b.tools.map(t=>t.function?.name||t.name).sort();
        const team=["team","repair","limit","unclear"].includes(scenario);
        const readOnly=team&&[1,4,7].includes(n);
        assert.deepEqual(names,readOnly?["glob","grep","read"]:["edit","glob","grep","read","write"]);
        if(scenario==="reject"){res.writeHead(401);res.end(key);return}
        if(scenario==="stop")return;
        res.writeHead(200,{"Content-Type":"text/event-stream",Connection:"close"});
        if(kind!=="chat/completions")return complete(res,b,kind);
        if(team&&n===1)return chat(res,b,"plan-marker");
        if(team&&n===4) {
            assert(raw.includes("plan-marker")&&raw.includes("new.txt")&&raw.includes("builder-marker"));
            if(scenario==="unclear")return chat(res,b,"CHANGES_REQUESTED");
            if(scenario!=="team")return chat(res,b,"CHANGES_REQUESTED\nplease-repair");
            return chat(res,b,"APPROVE\nreview-marker");
        }
        if(team)assert(raw.includes("plan-marker"));
        if(team&&n===5){
            assert(raw.includes("please-repair")&&raw.includes("builder-marker"));
            return chat(res,b,null,"edit",{path:"new.txt",oldString:"lab/beta",newString:"repaired-file"});
        }
        if(team&&n===6)return chat(res,b,"builder-repaired");
        if(team&&n===7){
            assert(raw.includes("repaired-file")&&raw.includes("builder-repaired"));
            return chat(res,b,scenario==="limit"?"CHANGES_REQUESTED\nmore-changes":"APPROVE\nrechecked");
        }
        if(scenario==="race"&&n<=2){
            pending.push([res,b]);
            if(n===2){
                assert.notEqual(b.model,requests[0].model);
                for(const [r,x] of pending) chat(r,x,null,"write");
            }
            return;
        }
        if(scenario==="edit"){
            if(n===1)return chat(res,b,null,"read",{path:"hello.txt"});
            if(n===2){
                assert.match(b.messages.at(-1).content,/before/);
                return chat(res,b,null,"edit",{path:"hello.txt",oldString:"before",newString:"after"});
            }
            return chat(res,b,"edited");
        }
        if(scenario==="outside"){
            if(n===1)return chat(res,b,null,"read",{path:path.join(root,"outside.txt")});
            assert(!raw.includes("private-outside-999"));
            return chat(res,b,"kept private");
        }
        if(scenario==="blocked")return chat(res,b,null,"shell");
        if(!b.messages.some(m=>m.role==="tool"))return chat(res,b,null,"write");
        assert.match(b.messages.at(-1).content,/successfully/);
        chat(res,b,team?"builder-marker":"done-"+b.model);
    } catch(e) {
        failure=e;
        res.destroy();
    }
});

async function test(){
    api.listen(0,"127.0.0.1");
    await once(api,"listening");
    const base="http://127.0.0.1:"+api.address().port+"/v1";
    const processHandle=spawn(exe,["__desktop"],{cwd:root,env,windowsHide:true});
    const lines=createInterface({input:processHandle.stdout})[Symbol.asyncIterator]();
    let id=0,state,project;
    async function rpc(cmd,fields={}){
        processHandle.stdin.write(JSON.stringify({cmd,id:++id,revision:state?.revision,...fields})+"\n");
        const {value}=await lines.next();
        assert(value,"desktop engine exited");
        assert(!value.includes(key),"secret echoed");
        const r=JSON.parse(value);
        assert.equal(r.id,id);
        assert(!r.error,cmd+" "+r.error);
        if(r.data.revision!=null)state=r.data;
        return r.data;
    }
    async function open(name){
        scenario=name;requests=[];pending=[];
        project=folder(name+" 项目");
        fs.writeFileSync(path.join(project,"hello.txt"),"before\n");
        fs.writeFileSync(path.join(project,"opencode.json"),"{bad-json");
        fs.writeFileSync(path.join(project,".env"),"PRIVATE=fixture-private-data\n");
        await rpc("open",{path:project});
    }
    async function until(fn){
        for(let i=0;i<500;i++){
            if(failure)throw failure;
            if(await fn())return;
            await wait(80);
        }
        throw Error("timeout in "+scenario+" after "+requests.length+" requests");
    }
    const output=()=>path.join(project,"new.txt");
    async function poll(){
        await until(async()=> (await rpc("poll")).task?.page==="Results");
        assert(!fs.existsSync(output()),"premature apply");
        if(failure)throw failure;
        const d=state.task, turn=d.chat.turns.at(-1);
        console.log(scenario,requests.length,turn.status,d.review||"",d.error||"");
        return turn;
    }
    async function save(model,wire="chat"){
        await rpc("save",{model,wire,base,key,remember:false});
        assert.equal(state.mode,"opencode");
    }
    async function run(name){
        await open(name);
        await rpc("review",{prompt:"测试需求 "+name,files:[{name:"sample.txt",text:"utf8 示例"}]});
        assert.equal(state.task.page,"Consent");
        assert.equal(state.task.cli,state.opencode);
        assert.equal(requests.length,0);
        await rpc("approve");
        if(name==="stop"){
            await until(()=>requests.length===1);
            await rpc("stop");
        }
        return poll();
    }
    try{
        await rpc("init");
        assert.equal(state.cli,null);
        assert(state.opencode && state.online);
        await save("lab/alpha");
        const answer=await run("single");
        assert.equal(answer.answer,"done-lab/alpha");
        assert.equal(requests.length,2);
        assert(JSON.stringify(requests[0]).includes("utf8 示例"));
        assert.match(state.task.patch,/new.txt/);
        await rpc("apply");
        assert(!fs.existsSync(output()));
        await rpc("approve");
        assert.equal(fs.readFileSync(output(),"utf8").trim(),"lab/alpha");
        assert.equal((await run("edit")).answer,"edited");
        assert.match(state.task.patch,/\+after/);
        assert.equal(fs.readFileSync(path.join(project,"hello.txt"),"utf8"),"before\n");
        fs.writeFileSync(path.join(root,"outside.txt"),"private-outside-999\n");
        assert.equal((await run("outside")).answer,"kept private");
        assert.equal(state.task.patch,"");
        await save("lab/beta");
        await open("race");
        await rpc("raceReview",{models:[0,1],prompt:"创建文件"});
        assert.equal(requests.length,0);
        await rpc("raceStart");
        await until(async()=> (await rpc("racePoll")).stage==="results");
        assert.equal(requests.length,4);
        assert(!fs.existsSync(output()));
        const diff=await rpc("raceDiff");
        assert.match(diff.patch,/lab\/alpha/);assert.match(diff.patch,/lab\/beta/);
        await rpc("racePick",{side:1});
        assert.match(state.task.patch,/lab\/beta/);
        console.log("race: 2 concurrent writers, 2 independent patches");
        await open("team");
        await rpc("teamReview",{members:[0,1,0].map((model,skill)=>({model,skill})),prompt:"创建文件并审查"});
        assert.equal(requests.length,0);
        await rpc("teamStart");
        const team=await poll();
        assert.match(team.answer,/review-marker/);
        assert.match(state.task.patch,/lab\/beta/);
        assert.equal(requests.length,4);
        for(const name of ["repair","limit","unclear"]){
            await open(name);
            await rpc("teamReview",{members:[0,1,0].map((model,skill)=>({model,skill})),repairs:1,prompt:"创建文件并复审"});
            assert.equal(state.team.maxCalls,5);
            assert.equal(requests.length,0);
            await rpc("teamStart");
            const result=await poll();
            const steps=result.messages.map(m=>m.kind);
            assert.equal(requests.length,name==="unclear"?4:7);
            if(name==="unclear")assert.deepEqual(steps,["plan","build","check","unclear"]);
            else{
                assert.deepEqual(steps.slice(0,8),["plan","build","check","changes","system","build","check",name==="limit"?"changes":"accept"]);
                assert.match(state.task.patch,/repaired-file/);
                assert.equal(steps.length,name==="limit"?9:8);
            }
        }
        for(const name of ["reject","blocked","stop"]){
            const turn=await run(name);
            assert.equal(turn.status,name==="stop"?"stopped":"failed");
            assert.equal(state.task.patch,"");
            assert.equal(requests.length,1);
        }
        for(const wire of ["responses","messages"]){
            await save("lab/alpha",wire);
            assert.equal((await run(wire)).answer,wire+"-ok");
            assert.equal(requests.length,1);
        }
        console.log("PASS packaged OpenCode without Codex");
    }finally{
        const closed=once(processHandle,"close");
        processHandle.stdin.end();
        api.closeAllConnections();
        await closed;
    }
}
test().catch(e=>{console.error(e);process.exitCode=1}).finally(()=>{
    api.close();
    fs.rmSync(root,{recursive:true,force:true,maxRetries:3});
});
