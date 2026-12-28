// Run with node scripts/test-agent-roster.cjs. No app process, account or API.
"use strict";
const assert=require("node:assert/strict"), fs=require("node:fs"), vm=require("node:vm");
const context=vm.createContext({
 state:{models:[],task:null,selected:null,cli:"fixture"},
 library:{peers:[],adapters:{names:[]}},directAgents:()=>[],t:(_,en)=>en
});
vm.runInContext(fs.readFileSync(require.resolve("../desktop/agents.js"),"utf8"),context);
const {assignTeam,availableAgents,selectedAgents,syncAgentPicks,state}=context;
const roles=["plan","build","review"];
const permissions=Array.from({length:7},(_,mask)=>roles.filter((_,i)=>(mask+1)&(1<<i)));
let combinations=0;
function test(members){
 // Independently enumerate every possible writer/planner combination.
 const feasible=members.some(a=>a.roles.includes("plan")&&members.some(b=>
  b.roles.includes("build")&&members.some(m=>m.roles.includes("review"))&&
  members.every(m=>m===a||m===b||m.roles.includes("review"))));
 const assigned=assignTeam(members);
 assert.equal(!!assigned,feasible,JSON.stringify(members));
 if(assigned){
  assert(assigned.length>=3);
  assert.deepEqual(new Set(assigned),new Set(members.map(m=>m.key)));
  assert.equal(new Set(assigned.slice(2)).size,assigned.length-2);
  assigned.forEach((key,i)=>assert(members[key].roles.includes(roles[Math.min(i,2)])));
 }
 combinations++;
 if(members.length<4){
  for(const ps of permissions)test([...members,{key:String(members.length),roles:ps}]);
 }
}
test([]);
state.models=Array.from({length:3},()=>({model:"test",base:"fixture",ready:true}));
const entries=availableAgents();
assert.equal(new Set(entries.map(a=>a.identity)).size,4);
vm.runInContext('agentPicks.set("",new Set([availableAgents()[2].identity]))',context);
state.task={root:"alpha"};
syncAgentPicks();
assert.equal(selectedAgents()[0].key,"1");
state.models.shift();syncAgentPicks("delete",{index:0});
assert.equal(selectedAgents()[0].key,"0");
state.task={root:"beta"};assert.equal(selectedAgents()[0].key,"login");
state.task={root:"alpha"};syncAgentPicks("save",{index:0});
assert.equal(selectedAgents().length,0);
const plugin={id:"diff",name:"Diff",version:"1.0",revision:"a",enabled:false,roles:["review"]};
context.library.adapters.plugins=[plugin];
assert(!availableAgents().some(a=>a.key==="plugin:diff"));
plugin.enabled=true;
assert(!context.agentChoices("build").some(([key])=>key==="plugin:diff"));
assert(context.agentChoices("review").some(([key])=>key==="plugin:diff"));
vm.runInContext('agentPicks.set(projectKey(),new Set([availableAgents().at(-1).identity]))',context);
assert.equal(selectedAgents()[0].key,"plugin:diff");
plugin.revision="b";
assert.equal(selectedAgents().length,0);
console.log("PASS",combinations,"role combinations, project scope, model changes");
