const fs=require("node:fs"),os=require("node:os"),path=require("node:path"),net=require("node:net");
const {spawnSync}=require("node:child_process");
const home=os.homedir(),win=process.platform==="win32";
const nodeWin="/mnt/c/Program Files/nodejs/node.exe";
const exists=fs.existsSync;
function dirs(p){try{return fs.readdirSync(p,{withFileTypes:true}).filter(x=>x.isDirectory()).map(x=>path.join(p,x.name))}catch{return []}}
function json(p){try{return JSON.parse(fs.readFileSync(p,"utf8"))}catch{return null}}
function project(cwd){
 let p=cwd;
 while(p && path.isAbsolute(p)){
  const f=path.join(p,"Packages","manifest.json");
  if(exists(f))return f;
  if(path.dirname(p)===p)break;
  p=path.dirname(p);
 }
 return null;
}
function plugin(agent,cwd){
 const clients=agent?[agent]:["codex","claude","dsh"];
 return clients.some(a=>{
  const root=path.join(home,"."+a);
  const local=[path.join(root,"skills"),path.join(home,".agents","skills"),path.join(cwd,".agents","skills"),path.join(cwd,"."+a,"skills")];
  const installed=local.some(d=>exists(path.join(d,"using-unity","SKILL.md")));
  const cache=path.join(root,"plugins","cache");
  return installed||dirs(cache).some(m=>dirs(m).some(d=>/unity/i.test(path.basename(d))&&[d,...dirs(d)].some(v=>exists(path.join(v,"skills","using-unity","SKILL.md")))));
 });
}
async function unity(url="http://127.0.0.1:8080/mcp"){
 const signal=AbortSignal.timeout(3200);
 const headers={"Content-Type":"application/json",Accept:"application/json, text/event-stream"};
 async function rpc(method,params,id){
  const res=await fetch(url,{method:"POST",headers,redirect:"error",signal,body:JSON.stringify({jsonrpc:"2.0",method,id,params})});
  if(!res.ok)throw Error(String(res.status));
  const sid=res.headers.get("mcp-session-id");if(sid)headers["Mcp-Session-Id"]=sid;
  if(!id){await res.body?.cancel();return}
  if(!res.headers.get("content-type")?.includes("event-stream"))return (await res.json()).result;
  let str="";
  for await(const part of res.body){
   str+=Buffer.from(part).toString();
   for(const line of str.split("\n").slice(0,-1))if(line.startsWith("data:")){
    const msg=JSON.parse(line.slice(5));if(msg.id===id)return msg.result;
   }
  }
 }
 try{
  const init=await rpc("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"wiki-doctor",version:"1"}},1);
  if(!init?.serverInfo)return false;
  headers["MCP-Protocol-Version"]=init.protocolVersion;
  await rpc("notifications/initialized",{});
  const list=await rpc("tools/list",{},2);
  return !!list?.tools?.some(t=>["manage_editor","manage_scene","manage_gameobject"].includes(t.name));
 }catch{return false}
 finally{if(headers["Mcp-Session-Id"])await fetch(url,{method:"DELETE",headers,redirect:"error",signal:AbortSignal.timeout(400)}).catch(()=>{})}
}
function blender(port=9876){
 return new Promise(resolve=>{
  const s=net.connect(port,"127.0.0.1");let buf="";
  const end=ok=>{clearTimeout(timer);s.destroy();resolve(ok)};
  const timer=setTimeout(()=>end(false),2300);
  s.on("error",()=>end(false)).on("end",()=>end(false));
  s.on("connect",()=>s.write(JSON.stringify({type:"ping",params:{}})));
  s.on("data",data=>{buf+=data;if(buf.length>8192)return end(false);
    try{const r=JSON.parse(buf);end(r.status==="success"&&r.result?.pong===true)}catch{}});
 });
}
const row=(name,ok,version="")=>({name,ok,status:ok===null?"Не удалось проверить":ok?"Установлен"+version:"Не обнаружен"});
async function diagnose(kind,cwd,agent){
 if(!win&&exists(nodeWin)){
  const local=kind==="unity"&&agent?plugin(agent,cwd):false;
  const converted=cwd.replace(/^\/mnt\/([a-z])\//i,"$1:/");
  const launch="const root=process.argv[1]||require('node:path').join(require('node:os').homedir(),'.dsh','profiles');require(require('node:path').join(root,'wiki-doctor.cjs')).main(process.argv.slice(2))";
  const r=spawnSync(nodeWin,["-e",launch,process.env.WIKI_DOCTOR_WINDOWS_DIR||"",kind,"--json",converted,agent||""],{encoding:"utf8",timeout:6000});
  if(!r.stdout)throw Error("Windows probe unavailable");
  const rows=JSON.parse(r.stdout);
  if(kind==="unity"&&agent)rows[0]=row("Unity Agent Plugin",local);
  return rows;
 }
 const rows=[];
 if(kind==="unity"){
  rows.push(row("Unity Agent Plugin",plugin(agent,cwd)));
  let f=project(cwd);
  if(!f && path.basename(cwd).toLowerCase()==="unityprojects"){
   const candidates=dirs(cwd).map(project).filter(Boolean);
   if(candidates.length===1)f=candidates[0];
  }
  const deps=f&&json(f)?.dependencies;
  const dep=deps?.["com.coplaydev.unity-mcp"];
  rows.push(row("CoplayDev Unity MCP",deps?!!dep:null,dep?.match(/v?\d+\.\d+\.\d+/)?.[0]?.replace(/^v?/," v")||""));
 }else{
  const roots=dirs(win?path.join(home,"AppData/Roaming/Blender Foundation/Blender"):path.join(home,".config/blender"));
  const addon=[...roots.map(d=>path.join(d,"scripts")),process.env.BLENDER_USER_SCRIPTS].some(d=>d&&exists(path.join(d,"addons/blender_mcp.py")));
  rows.push(row("Blender MCP Add-on",addon));
 }
 const ok=kind==="unity"?await unity():await blender();
 if(kind==="blender"&&ok)rows[0]=row(rows[0].name,true);
 rows.push({name:"MCP Server",ok,status:ok?"Доступен":"Недоступен"});
 return rows;
}
function target(name,args={}){
 const m=/^mcp__(unityMCP|unity-editor-mcp|unity|unity_mcp|blender|blender_mcp|blender-mcp)__/i.exec(name);
 if(m)return /^unity/i.test(m[1])?"unity":"blender";
 if(!/^(Bash|PowerShell|shell_command|exec_command|pwsh|terminal)$/i.test(name))return;
 const command=String(args.command||args.cmd||"");
 const match=/^\s*(?:&\s*)?["']?(?:[A-Za-z]:[\\/][^"'\n]*[\\/]|[~/][^\s"']*[\\/])?(unity|blender)(?:\.exe)?["']?(?:\s|$)/i.exec(command);
 if(match&&!/^\s*(?:echo|cat|ls|git|type|grep|rg|Get-Content)\s/i.test(command))return match[1].toLowerCase();
}
function request(text){
 const m=/^\s*(?:пожалуйста[, ]+)?(?:подключись к|открой|запусти|проверь подключение к|connect to|open|start)\s+(unity|blender|юнити|блендер)(?:\s|[.,!?]|$)/iu.exec(text);
 return m?(/^(unity|юнити)$/iu.test(m[1])?"unity":"blender"):undefined;
}
const format=rows=>rows.map(r=>r.name+" — "+r.status).join("\n");
async function warning(kind,cwd,agent){
 if(!kind)return "";
 try{
 const rows=await diagnose(kind,cwd||process.cwd(),agent);
 if(rows.every(r=>r.ok))return "";
 return format(rows)+"\nСначала сообщи пользователю. Не устанавливай и не запускай ничего без согласия.";
 }catch{return "wiki doctor: не удалось проверить "+kind+". Сначала сообщи пользователю."}
}
async function main(argv){
 const [mode,flag,cwd,agent]=argv;
 if(mode==="hook"){
  const ev=JSON.parse(fs.readFileSync(0,"utf8"));
  const prompt=ev.hook_event_name==="UserPromptSubmit";
  const kind=prompt?request(ev.prompt):target(ev.tool_name,ev.tool_input);
  const msg=await warning(kind,ev.cwd,flag);
  if(msg){
   const output={hookEventName:ev.hook_event_name};
   if(prompt||msg.includes("MCP Server — Доступен"))output.additionalContext=msg;
   else Object.assign(output,{permissionDecision:"deny",permissionDecisionReason:msg});
   console.log(JSON.stringify({systemMessage:msg.split("\nСначала")[0],hookSpecificOutput:output}));
  }
 }else{
  if(!["unity","blender"].includes(mode))throw Error("wiki doctor unity|blender");
  const rows=await diagnose(mode,cwd||process.cwd(),agent);
  console.log(flag==="--json"?JSON.stringify(rows):format(rows));
  if(rows.some(r=>!r.ok))process.exitCode=1;
 }
}
module.exports={target,request,warning,unity,blender,diagnose,main};
if(require.main===module)main(process.argv.slice(2)).catch(e=>{console.error(e.message);process.exitCode=2});
