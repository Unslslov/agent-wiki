import doctor from "./wiki-doctor.cjs";
export function apply(ctx){
 const seen=new WeakSet();
 ctx.on("agent/pre-step",async({agent,messages},next)=>{
  const decision=await next();
  if(decision.kind==="reject")return decision;
  const last=decision.messages.at(-1);
  if(last?.source?.kind==="user"&&!seen.has(last)){
   seen.add(last);
   const kind=doctor.request(last.content?.[0]?.text||"");
   if(kind){
    const msg=await doctor.warning(kind,agent.session.header.cwd,"dsh");
    if(msg)return {...decision,messages:[...decision.messages.slice(0,-1),{...last,content:[...last.content,{type:"text",text:"[wiki doctor]\n"+msg}]}]};
   }
  }
  return decision;
 });
 ctx.on("tools/pre-execute",async(exec,next)=>{
  const kind=doctor.target(exec.name,exec.arguments);
  if(!kind)return next();
  const msg=await doctor.warning(kind,exec.agent?.session?.header?.cwd,"dsh");
  if(!msg)return next();
  if(!msg.includes("MCP Server — Доступен"))return {kind:"deny",reason:msg};
  const decision=await next();
  return decision.kind==="allow"?{kind:"ask",reason:msg}:decision;
 });
}
