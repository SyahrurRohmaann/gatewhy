import { spawn } from 'child_process';
const CLI = 'C:\\Program Files\\ArtCraft\\FigCraft\\figcraft-cli.exe';
const p = spawn(CLI, ['mcp','--headless','--automation-allow-server','ws://192.168.1.7:47900','--automation-read-root','D:\\Project Web\\gatewhy','--automation-write-root','D:\\Project Web\\gatewhy'], { stdio: ['pipe','pipe','pipe'] });
let buf = '', idSeq = 4000, pending = new Map();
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
async function batch(commands, label){
  const r = await request('tools/call', { name:'batch', arguments:{ commands, label } });
  return textOf(r);
}
function rng(seed){ let s = seed>>>0; return function(){ s = (s*1664525 + 1013904223)>>>0; return s/4294967296; }; }
const FONT = 'IBM Plex Mono';
const VOID = '#000000', LUMIN = '#FFFFFF';
const INK_DIM = '#B8B8B8', INK_FAINT = '#8C8C8C';
const HAIR = '#E6E6E6', HAIR_FAINT = '#2E2E2E';
const T = (chars, x, y, o={}) => ({ command:'text.create', params:{
  characters:chars, x, y,
  ...(o.w ? { width:o.w } : {}),
  props:{ fontFamily:FONT, fontSize:o.size||12, fill:o.fill||LUMIN,
    ...(o.weight ? { fontWeight:o.weight } : {}),
    ...(o.ls ? { letterSpacing:o.ls } : {}),
    ...(o.w ? { textAutoResize:'height' } : {}) },
}});
const R = (x, y, w, h, fill, props={}) => ({ command:'node.create', params:{ type:'rectangle', x, y, width:w, height:h, props:{ fill, cornerRadius:0, ...props } } });
function fieldPaths(){
  const rand = rng(20261205);
  const BARS = 220, W = 640, H = 180;
  const hs = [];
  for (let i=0;i<BARS;i++){
    const base = 0.30 + 0.42*Math.pow(0.5+0.5*Math.sin(i/26), 2);
    const noise = (rand()-0.5)*0.34;
    const spike = (i>150 && i<158) ? 0.38 : 0;
    hs.push(Math.max(0.04, Math.min(0.96, base+noise+spike)));
  }
  let d = '';
  const step = W/BARS;
  for (let i=0;i<BARS;i++){
    const h = hs[i]*H*0.82, x = i*step, y = H-h-10;
    d += `M${x.toFixed(1)} ${y.toFixed(1)}V${(y+h).toFixed(1)}`;
  }
  const sinePts = [];
  for (let x=0;x<=W;x+=10){
    const y = H*0.52 + Math.sin(x/140)*H*0.20 + Math.sin(x/47)*H*0.05;
    sinePts.push([x, Math.max(4, Math.min(H-4, y))]);
  }
  return { bars:d, sinePts };
}
const FP = fieldPaths();
const b2 = [
  T('GATEWHY', 48, 20, { size:18, weight:600, ls:'34%' }),
  T('AI GATEWAY · 127.0.0.1:8080', 48, 46, { size:11, ls:'22%', fill:INK_FAINT }),
  R(48, 66, 1344, 1, HAIR),
  R(902, 0, 122, 66, LUMIN),
  T('RINGKASAN', 918, 26, { size:12, ls:'20%', fill:VOID }),
  T('POOL', 1060, 26, { size:12, ls:'20%' }),
  T('MODEL', 1140, 26, { size:12, ls:'20%' }),
  T('LOG', 1240, 26, { size:12, ls:'20%' }),
  T('PENGATURAN', 1300, 26, { size:12, ls:'20%' }),
  T('■ GATEWAY OK · /healthz 200', 48, 82, { size:12, ls:'14%' }),
  T('POOL 2/3 KEY SEHAT', 352, 82, { size:12, ls:'14%', fill:INK_DIM }),
  T('UPSTREAM INFERENCE.DAHL.GLOBAL', 560, 82, { size:12, ls:'14%', fill:INK_DIM }),
  T('UTC --:--:--', 1264, 82, { size:12, ls:'14%', fill:INK_FAINT }),
  R(48, 108, 1344, 1, HAIR_FAINT),
  T('PAPAN\nPOOL', 48, 148, { size:80, weight:600, w:520 }),
  T('Empat key di satu baris pandang. Status tertulis apa adanya: cooldown dengan sisa waktunya, retire dengan alasannya. Baca barisnya, bukan warnanya.', 48, 340, { size:13, fill:INK_DIM, w:440 }),
  { command:'frame.create', params:{ name:'Field Trafik', x:640, y:148, width:752, height:236, props:{ fill:VOID, stroke:HAIR, strokeWeight:1, cornerRadius:0 } } },
  T('FIELD / TRAFIK 24 JAM', 656, 162, { size:11, ls:'18%', fill:INK_DIM }),
  T('REQ·DTK ▸ DEMO', 1248, 162, { size:11, ls:'18%', fill:INK_DIM }),
  R(640, 188, 752, 1, HAIR_FAINT),
  { command:'vector.create', params:{ x:696, y:200, width:640, height:180, path:FP.bars, props:{ stroke:LUMIN, strokeWeight:1.4 } } },
  { command:'vector.create', params:{ x:696, y:200, width:640, height:180, points:FP.sinePts, props:{ stroke:VOID, strokeWeight:1.4 } } },
  R(1120, 252, 8, 8, VOID),
  R(1136, 238, 150, 18, VOID),
  T('ONSET 09:41 · 429', 1140, 241, { size:12, weight:600 }),
  T('BAR = REQUEST PER MENIT', 656, 392, { size:11, ls:'14%', fill:INK_FAINT }),
  T('SINE = BASELINE HARIAN', 1180, 392, { size:11, ls:'14%', fill:INK_FAINT }),
];
(async () => {
  await request('initialize', { protocolVersion:'2024-11-05', capabilities:{}, clientInfo:{name:'gatewhy-agent',version:'0.1'} });
  send({ jsonrpc:'2.0', method:'notifications/initialized' });
  await run('collab.join', { link:'figcraft://join?host=192.168.1.7:47900&file=local&token=local-3d6e5950c85' });
  await sleep(3000);
  const peers = await run('collab.peers', {});
  console.log('PEERS_LIVE:', /"status":"live"/.test(peers));
  console.log('SHELL:', (await batch(b2, 'Gatewhy shell + field')).slice(0,2200));
  await sleep(2000);
  const shotRes = await request('tools/call', { name:'screenshot', arguments:{ ids:['21474836488'], maxSize:1400 } });
  const txt = textOf(shotRes);
  console.log('SCREENSHOT tail chars:', txt.length, txt.slice(-200));
  /* screenshot tool may return image content parts; extract base64 if present */
  try {
    const parts = shotRes.content || [];
    for (const c of parts) {
      if (c.type === 'image' && c.data) {
        const fs = await import('fs');
        fs.writeFileSync('tools/figcraft/figcraft-shot.png', Buffer.from(c.data, 'base64'));
        console.log('SAVED tools/figcraft/figcraft-shot.png bytes=', Buffer.from(c.data,'base64').length);
      }
    }
  } catch(e) { console.log('save shot failed:', e.message); }
  p.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try{p.kill();}catch{} process.exit(1); });
setTimeout(()=>{ console.log('GLOBAL TIMEOUT'); try{p.kill();}catch{} process.exit(2); }, 240000);
