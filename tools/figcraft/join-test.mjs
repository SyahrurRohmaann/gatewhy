import { spawn } from 'child_process';
const CLI = 'C:\\Program Files\\ArtCraft\\FigCraft\\figcraft-cli.exe';
const p = spawn(CLI, ['mcp','--headless','--automation-allow-server','ws://192.168.1.7:47900','--automation-read-root','D:\\Project Web\\gatewhy','--automation-write-root','D:\\Project Web\\gatewhy'], { stdio: ['pipe','pipe','pipe'] });
let buf = '', idSeq = 100, pending = new Map();
function send(o){ p.stdin.write(JSON.stringify(o)+'\n'); }
function request(method, params){ const id = ++idSeq; return new Promise((res,rej)=>{ pending.set(id,{res,rej}); send({jsonrpc:'2.0',id,method,params}); }); }
p.stderr.on('data', d => { const s = d.toString().trim(); if (s) console.error('[stderr]', s.slice(0,300)); });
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
  if (!result) return '(empty)';
  if (Array.isArray(result.content)) return result.content.map(c => c.text || '').join('\n');
  return JSON.stringify(result).slice(0, 3000);
}
(async () => {
  const init = await request('initialize', { protocolVersion:'2024-11-05', capabilities:{}, clientInfo:{name:'gatewhy-agent',version:'0.1'} });
  console.log('INIT', JSON.stringify(init.serverInfo));
  send({ jsonrpc:'2.0', method:'notifications/initialized' });
  const run = async (command, params={}) => {
    const r = await request('tools/call', { name:'run_command', arguments:{ command, params } });
    return textOf(r);
  };
  console.log('--- collab.join ---');
  console.log(await run('collab.join', { link:'figcraft://join?host=192.168.1.7:47900&file=local&token=local-3d6e5950c85' }));
  for (let k=0;k<6;k++){
    await sleep(2500);
    const peers = await run('collab.peers', {});
    console.log('--- peers try', k, '---');
    console.log(peers.slice(0,1500));
    if (/live|connected|joined/i.test(peers) && !/connecting/i.test(peers)) break;
  }
  console.log('--- inspect_document depth 2 ---');
  console.log((await run('inspect_document', { depth:2 })).slice(0,3000));
  console.log('--- text.fonts (first 40 lines) ---');
  console.log((await run('text.fonts', {})).slice(0,2500));
  p.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try{p.kill();}catch{} process.exit(1); });
setTimeout(()=>{ console.log('GLOBAL TIMEOUT'); try{p.kill();}catch{} process.exit(2); }, 120000);
