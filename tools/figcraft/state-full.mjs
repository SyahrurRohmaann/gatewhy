import { spawn } from 'child_process';
const CLI = 'C:\\Program Files\\ArtCraft\\FigCraft\\figcraft-cli.exe';
const p = spawn(CLI, ['mcp','--headless','--automation-allow-server','ws://192.168.1.7:47900','--automation-read-root','D:\\Project Web\\gatewhy','--automation-write-root','D:\\Project Web\\gatewhy'], { stdio: ['pipe','pipe','pipe'] });
let buf = '', idSeq = 13000, pending = new Map();
function send(o){ p.stdin.write(JSON.stringify(o)+'\n'); }
function request(method, params){ const id = ++idSeq; return new Promise((res,rej)=>{ pending.set(id,{res,rej}); send({jsonrpc:'2.0',id,method,params}); }); }
p.stderr.on('data', ()=>{});
p.stdout.on('data', d => {
  buf += d.toString();
  let i;
  while ((i = buf.indexOf('\n')) >= 0) {
    const line = buf.slice(0,i); buf = buf.slice(i+1);
    if (!line.trim()) continue;
    let j; try { j = JSON.parse(line); } catch { continue; }
    if (j.id && pending.has(j.id)) { const {res,rej} = pending.get(j.id); pending.delete(j.id); j.error ? rej(new Error(JSON.stringify(j.error))) : res(j.result); }
  }
});
const sleep = ms => new Promise(r => setTimeout(r, ms));
function textOf(result){
  if (!result) return '';
  if (Array.isArray(result.content)) return result.content.map(c => c.text || '').join('\n');
  return JSON.stringify(result);
}
async function run(command, params={}){
  const r = await request('tools/call', { name:'run_command', arguments:{ command, params } });
  return textOf(r);
}
async function tool(name, args){
  const r = await request('tools/call', { name, arguments: args });
  return textOf(r);
}
function lines(txt){
  try {
    const j = JSON.parse(txt);
    const walk = (n, d) => {
      const b = n.absoluteBounds || {};
      console.log('  '.repeat(d) + `${n.id} ${n.type} "${n.name}" x=${b.x ?? n.x} y=${b.y ?? n.y} w=${b.width ?? n.width} h=${b.height ?? n.height}`);
      for (const c of (n.children||[])) walk(c, d+1);
    };
    walk(j, 0);
  } catch(e) { console.log('PARSEFAIL', txt.slice(0,400)); }
}
(async () => {
  await request('initialize', { protocolVersion:'2024-11-05', capabilities:{}, clientInfo:{name:'gatewhy-agent',version:'0.1'} });
  send({ jsonrpc:'2.0', method:'notifications/initialized' });
  await run('collab.join', { link:'figcraft://join?host=192.168.1.7:47900&file=local&token=local-3d6e5950c85' });
  await sleep(4000);
  for (let i=0;i<10;i++){
    const peers = await run('collab.peers', {});
    if (!peers.includes('"syncing":true')) { console.log('SYNCED after', i); break; }
    await sleep(2000);
  }
  console.log('--- PAGE LIST ---');
  console.log(await run('page.list', {}));
  console.log('--- SELECT PAGE 2 (Gatewhy) ---');
  console.log((await run('page.select', { id:21474836481 })).slice(0,300));
  await sleep(1000);
  console.log('--- FRAME 21474836488 depth1 ---');
  lines(await tool('get_node', { id:21474836488, depth:1 }));
  console.log('--- PAGE2 21474836481 depth1 ---');
  lines(await tool('get_node', { id:21474836481, depth:1 }));
  console.log('--- SELECT PAGE 1 ---');
  console.log((await run('page.select', { id:1 })).slice(0,300));
  await sleep(1000);
  console.log('--- PAGE1 1 depth1 ---');
  lines(await tool('get_node', { id:1, depth:1 }));
  p.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try{p.kill();}catch{} process.exit(1); });
setTimeout(()=>{ console.log('TIMEOUT'); try{p.kill();}catch{} process.exit(2); }, 180000);
