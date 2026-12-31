const d=require('./wiki-doctor.cjs'), assert=require('node:assert/strict');
const net=require('node:net'),http=require('node:http');
async function server(s,fn){
 await new Promise(resolve=>s.listen(0,'127.0.0.1',resolve));
 try{await fn(s.address().port)}finally{s.close()}
}
(async()=>{
 for(const [name,input,result] of [
 ['mcp__unityMCP__manage_scene',{},'unity'],['mcp__unity-editor-mcp__foo',{},'unity'],
 ['mcp__blender__look',{},'blender'],['Bash',{command:'unity mcp'},'unity'],
 ['Bash',{command:'"C:/Program Files/Blender/blender.exe" -b'},'blender'],
 ['Bash',{command:'npm run backend'},undefined],['Bash',{command:'git status'},undefined],
 ['Bash',{command:'cat docs/unity'},undefined],['mcp__wiki__wiki_read',{},undefined],
 ['mcp__postgres__query',{},undefined]])assert.equal(d.target(name,input),result);
 assert.equal(d.request('Сделай бэкенд для Unity'),undefined);
 assert.equal(d.request('Подключись к Blender'),'blender');
 await server(net.createServer(s=>s.once('data',data=>{
 assert.equal(JSON.parse(data).type,'ping');s.end('{"status":"success","result":{"pong":true}}')
 })),async port=>assert.equal(await d.blender(port),true));
 await server(net.createServer(s=>s.once('data',()=>s.end('{}'))),async port=>assert.equal(await d.blender(port),false));
 for(const ok of [true,false]){
 await server(http.createServer(async(req,res)=>{
 let body='';for await(const chunk of req)body+=chunk;
 const {method,id}=JSON.parse(body);
 assert.ok(['initialize','notifications/initialized','tools/list'].includes(method));
 if(!id){res.writeHead(202);res.end();return}
 const result=id===1?{protocolVersion:'2025-06-18',serverInfo:{name:'unity'}}:{tools:[{name:ok?'manage_scene':'other'}]};
 res.writeHead(200,{'Content-Type':'text/event-stream'});res.end('data: '+JSON.stringify({result,id})+'\n\n');
 }),async port=>assert.equal(await d.unity('http://127.0.0.1:'+port+'/mcp'),ok));
 }
 const hooks={};(await import('./wiki-doctor-dsh.mjs')).apply({on:(k,f)=>hooks[k]=f});
 assert.equal(await hooks['tools/pre-execute']({name:'mcp__db__query'},()=>42),42);
 console.log('doctor tests OK')
})().catch(e=>{console.error(e);process.exitCode=1});
