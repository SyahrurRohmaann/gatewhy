import { spawn } from 'child_process';
const CLI = 'C:\\Program Files\\ArtCraft\\FigCraft\\figcraft-cli.exe';
const p = spawn(CLI, ['mcp','--headless','--automation-allow-server','ws://192.168.1.7:47900','--automation-read-root','D:\\Project Web\\gatewhy','--automation-write-root','D:\\Project Web\\gatewhy'], { stdio: ['pipe','pipe','pipe'] });
let buf = '', idSeq = 5000, pending = new Map();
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
let sine = 'M0 ';
const pts = [];
for (let x=0;x<=640;x+=10){
  const y = 180*0.52 + Math.sin(x/140)*180*0.20 + Math.sin(x/47)*180*0.05;
  pts.push(y);
  sine += `L${x} ${y.toFixed(1)}`;
}
console.log('sine len=', sine.length, 'minY=', Math.min(...pts).toFixed(1), 'maxY=', Math.max(...pts).toFixed(1));
console.log('head:', sine.slice(0,120));
(async () => {
  await request('initialize', { protocolVersion:'2024-11-05', capabilities:{}, clientInfo:{name:'gatewhy-agent',version:'0.1'} });
  send({ jsonrpc:'2.0', method:'notifications/initialized' });
  await run('collab.join', { link:'figcraft://join?host=192.168.1.7:47900&file=local&token=local-3d6e5950c85' });
  await sleep(2500);
  const tests = {
    'sine_exact': sine,
    'sine_clamped': (()=>{ let s='M0 '; for (let x=0;x<=640;x+=10){ const y=93.6+Math.sin(x/140)*36+Math.sin(x/47)*9; s+=`L${x} ${Math.max(4,Math.min(176,y)).toFixed(1)}`;} return s; })(),
    'sine_points_param': null,
  };
  for (const [name, path] of Object.entries(tests)) {
    if (path) {
      const r = await run('vector.create', { x:1600, y:600, width:640, height:180, path, props:{ stroke:'#FFFFFF', strokeWeight:1.4 } });
      console.log(name, '=>', r.slice(0,160));
    } else {
      const points = [];
      for (let x=0;x<=640;x+=10){ const y=93.6+Math.sin(x/140)*36+Math.sin(x/47)*9; points.push([x, Math.max(4,Math.min(176,y))]); }
      const r = await run('vector.create', { x:1600, y:900, width:640, height:180, points, props:{ stroke:'#FFFFFF', strokeWeight:1.4 } });
      console.log(name, '=>', r.slice(0,160));
    }
  }
  p.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try{p.kill();}catch{} process.exit(1); });
setTimeout(()=>{ console.log('TIMEOUT'); try{p.kill();}catch{} process.exit(2); }, 150000);
