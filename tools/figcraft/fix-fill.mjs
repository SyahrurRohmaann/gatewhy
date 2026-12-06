import { spawn } from 'child_process';
import { writeFileSync } from 'fs';
const CLI = 'C:\\Program Files\\ArtCraft\\FigCraft\\figcraft-cli.exe';
const p = spawn(CLI, ['mcp','--headless','--automation-allow-server','ws://192.168.1.7:47900','--automation-read-root','D:\\Project Web\\gatewhy','--automation-write-root','D:\\Project Web\\gatewhy'], { stdio: ['pipe','pipe','pipe'] });
let buf = '', idSeq = 6000, pending = new Map();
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
(async () => {
  await request('initialize', { protocolVersion:'2024-11-05', capabilities:{}, clientInfo:{name:'gatewhy-agent',version:'0.1'} });
  send({ jsonrpc:'2.0', method:'notifications/initialized' });
  await run('collab.join', { link:'figcraft://join?host=192.168.1.7:47900&file=local&token=local-3d6e5950c85' });
  await sleep(2500);
  console.log('SET_FILL:', (await run('node.set', { ids:[21474836488], fill:'#000000' })).slice(0,300));
  await sleep(1500);
  const shotRes = await request('tools/call', { name:'screenshot', arguments:{ ids:[21474836488], maxSize:1400 } });
  for (const c of (shotRes.content || [])) {
    if (c.type === 'image' && c.data) {
      writeFileSync('tools/figcraft/figcraft-shot2.png', Buffer.from(c.data, 'base64'));
      console.log('SAVED figcraft-shot2.png bytes=', Buffer.from(c.data,'base64').length);
    }
  }
  /* also count layers on the page */
  const docRes = await request('tools/call', { name:'inspect_document', arguments:{ depth:1 } });
  const t = textOf(docRes);
  console.log('DOC chars:', t.length, 'hasGatewhyFrame:', t.includes('Gatewhy — Papan Pool (1440)'));
  p.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try{p.kill();}catch{} process.exit(1); });
setTimeout(()=>{ console.log('GLOBAL TIMEOUT'); try{p.kill();}catch{} process.exit(2); }, 180000);
