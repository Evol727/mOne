// Run with Node alone. No native window, model or network access required.
"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

async function test() {
 const sent = [];
 let deliver;
 const webview = {
  addEventListener(name, cb) {
   assert.equal(name, "message");
   deliver = data => cb({data});
  },
  postMessage(text) { sent.push(JSON.parse(text)); },
  postMessageWithAdditionalObjects() {}
 };
 const source = fs.readFileSync(path.join(__dirname, "../desktop/bridge.js"), "utf8");
 const events=[];
 const {rpc, frameTheme,notifyCompletion} = vm.runInNewContext(source + "\n({rpc,frameTheme,notifyCompletion})", {
  window: {chrome: {webview},dispatchEvent:e=>events.push(e.type)}, Event, state:{lang:"zh"}, TextEncoder, t: (_, en) => en
 });
 const a = rpc("init"), b = rpc("find", {cmd: "other", id: 999, text: "山野"});
 assert.deepEqual(sent, [{cmd:"init",id:1},{cmd:"find",id:2,text:"山野"}]);
 deliver(null);
 deliver({id:999, data:"unknown"});
 deliver({id:2, data:["match"]});
 deliver({id:2, error:"duplicate"});
 deliver({id:1, data:null});
 assert.deepEqual(await Promise.all([a, b]), [null, ["match"]]);
 const failure = rpc("review");
 deliver({id:3, error:"cancelled"});
 await assert.rejects(failure, /cancelled/);
 const post = webview.postMessage;
 webview.postMessage = () => { throw new Error("closed"); };
 await assert.rejects(rpc("init"), /closed/);
 webview.postMessage = post;

 const limit = 256 * 1024;
 const overhead = Buffer.byteLength(JSON.stringify({cmd:"find",id:5,text:""}));
 const text = "x".repeat(limit - overhead);
 const exact = rpc("find", {text});
 deliver({id:5, data:"ok"});
 assert.equal(await exact, "ok");
 await assert.rejects(rpc("find", {text: "山".repeat(90000)}), /too large/);
 await assert.rejects(rpc("find", {text: text+"x"}), /too large/);
 assert.equal(sent.length, 4);
 frameTheme(true);
 assert.deepEqual(sent.at(-1), {cmd:"frameTheme",dark:true});
 notifyCompletion([{status:"stopped"}]);
 assert.equal(sent.length,5);
 notifyCompletion([{status:"review",name:"private name",prompt:"private text"}]);
 assert.deepEqual(sent.at(-1), {cmd:"taskNotice",english:false,failed:false,review:true});
 deliver({event:"openTasks"});
 assert.deepEqual(events,["mone-tasks"]);
 console.log("PASS desktop bridge · private task notices · routing · reordered replies · errors · UTF-8 byte limit");
}
test().catch(error => { console.error(error); process.exitCode = 1; });
