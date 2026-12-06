import { spawn } from 'child_process';
const CLI = 'C:\\Program Files\\ArtCraft\\FigCraft\\figcraft-cli.exe';
const p = spawn(CLI, ['mcp','--headless','--automation-allow-server','ws://192.168.1.7:47900','--automation-read-root','D:\\Project Web\\gatewhy','--automation-write-root','D:\\Project Web\\gatewhy'], { stdio: ['pipe','pipe','pipe'] });
let buf = '', idSeq = 2000, pending = new Map();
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
const INK_DIM = '#B8B8B8', INK_FAINT = '#8C8C8C', INK_MID = '#404040';
const HAIR = '#E6E6E6', HAIR_DIM = '#737373', HAIR_FAINT = '#2E2E2E';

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
  let sine = 'M0 ';
  for (let x=0;x<=W;x+=10){
    const y = H*0.52 + Math.sin(x/140)*H*0.20 + Math.sin(x/47)*H*0.05;
    sine += `L${x} ${y.toFixed(1)}`;
  }
  return { bars:d, sine };
}
const FP = fieldPaths();

(async () => {
  await request('initialize', { protocolVersion:'2024-11-05', capabilities:{}, clientInfo:{name:'gatewhy-agent',version:'0.1'} });
  send({ jsonrpc:'2.0', method:'notifications/initialized' });
  await run('collab.join', { link:'figcraft://join?host=192.168.1.7:47900&file=local&token=local-3d6e5950c85' });
  await sleep(3000);
  const peers = await run('collab.peers', {});
  console.log('PEERS_LIVE:', /"status":"live"/.test(peers));

  /* ---- batch 1: page + variables + screen frame ---- */
  const b1 = [
    { command:'page.add', params:{ name:'Gatewhy — Papan Pool' } },
    { command:'variable.createCollection', params:{ name:'Color', modes:['Default'] } },
    { command:'variable.create', params:{ collection:'Color', name:'color/void', type:'color', value:VOID } },
    { command:'variable.create', params:{ collection:'Color', name:'color/lumin', type:'color', value:LUMIN } },
    { command:'variable.create', params:{ collection:'Color', name:'color/ink-dim', type:'color', value:INK_DIM } },
    { command:'variable.create', params:{ collection:'Color', name:'color/ink-faint', type:'color', value:INK_FAINT } },
    { command:'variable.create', params:{ collection:'Color', name:'color/hair', type:'color', value:HAIR } },
    { command:'frame.create', params:{ preset:'Desktop', name:'Gatewhy — Papan Pool (1440)', x:0, y:0 } },
  ];
  console.log('B1:', (await batch(b1, 'Gatewhy foundations')).slice(0,1800));

  /* ---- batch 2: shell (topbar, nav, strip, heading, field) ---- */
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
    { command:'vector.create', params:{ x:696, y:200, width:640, height:180, path:FP.sine, props:{ stroke:VOID, strokeWeight:1.4 } } },
    R(1120, 252, 8, 8, VOID),
    R(1136, 238, 150, 18, VOID),
    T('ONSET 09:41 · 429', 1140, 241, { size:12, weight:600 }),
    T('BAR = REQUEST PER MENIT', 656, 392, { size:11, ls:'14%', fill:INK_FAINT }),
    T('SINE = BASELINE HARIAN', 1180, 392, { size:11, ls:'14%', fill:INK_FAINT }),
  ];
  console.log('B2:', (await batch(b2, 'Gatewhy shell + field')).slice(0,2500));

  /* ---- batch 3: pool rows ---- */
  const b3 = [];
  b3.push(T('POOL KEY', 48, 424, { size:15, weight:600, ls:'30%' }));
  b3.push(T('SELEKSI WEIGHTED-RANDOM · 429 → COOLDOWN 60→300 DTK · 401/402/403 → RETIRE 30 MNT', 560, 430, { size:11, ls:'14%', fill:INK_FAINT }));
  b3.push(R(48, 456, 1344, 1, HAIR));
  const rows = [
    { name:'dahl-primary', mask:'sk-…a1b8 · HASH 9F2C…77', bobot:'1', status:'AKTIF', why:'2.148 request · tanpa insiden 24 jam', win:100, winLabel:'SIAGA PENUH', dashed:false, alias:'ALIAS · DEEPSEEK-UNCEN', model:'deepseek-ai/DeepSeek-V4-Flash-0731', btn:'PERIKSA · SEGERA', inv:false },
    { name:'backup-eu', mask:'sk-…e44d · HASH 41AB…02', bobot:'2', status:'COOLDOWN  [BARU 09:41]', why:'429 terakhir 09:41 · 42 dtk tersisa · berikut 120 dtk bila berulang', win:70, winLabel:'42 / 60 DTK', dashed:true, alias:'ALIAS · MINIMAX-M2.7', model:'MiniMaxAI/MiniMax-M2.7', btn:'PERIKSA · SEGERA', inv:false },
    { name:'legacy-key', mask:'sk-…9f2c · HASH B7E0…19', bobot:'1', status:'RETIRE', why:'401 dari upstream, key kemungkinan dicabut · kembali otomatis 18:24 lagi', win:61, winLabel:'18:24 / 30:00 MNT', dashed:false, alias:'ALIAS · GLM-UNCEN', model:'zai-org/GLM-5.3-Flash', btn:'PERIKSA KEY', inv:true },
    { name:'local-vllm', mask:'sk-…0000 · HASH 00C1…D4', bobot:'1', status:'BELUM TERDAFTAR', why:'Terdeteksi lokal di config: deployment vLLM belum masuk pool produksi', win:0, winLabel:'TIDAK ADA JENDELA', dashed:false, alias:'ALIAS · —', model:'local/Qwen3-32B', btn:'DAFTARKAN · SEGERA', inv:false },
  ];
  let ry = 478;
  for (const r of rows){
    const fg = r.inv ? VOID : LUMIN;
    const dim = r.inv ? '#5C5C5C' : INK_FAINT;
    const mid = r.inv ? INK_MID : INK_DIM;
    if (r.inv) b3.push(R(48, ry, 1344, 76, LUMIN));
    b3.push(T(r.name, 62, ry+12, { size:16, weight:600, ls:'6%', fill:fg }));
    b3.push(T(r.mask, 62, ry+36, { size:11, ls:'14%', fill:dim }));
    b3.push(T(r.bobot, 430, ry+16, { size:16, fill:fg }));
    b3.push(T(r.status, 540, ry+12, { size:13, weight:600, ls:'10%', fill:fg }));
    b3.push(T(r.why, 540, ry+36, { size:12, fill:mid, w:300 }));
    b3.push({ command:'node.create', params:{ type:'rectangle', x:880, y:ry+22, width:180, height:10, name:'win-'+r.name, props:{ fill:'none', stroke:r.inv?'#8C8C8C':HAIR_DIM, strokeWeight:1, cornerRadius:0, ...(r.dashed?{dashes:[4,3]}:{}) } } });
    if (r.win>0) b3.push(R(880, ry+22, Math.round(180*r.win/100), 10, fg));
    b3.push(T(r.winLabel, 880, ry+38, { size:11, ls:'14%', fill:dim }));
    b3.push(T(r.alias, 1100, ry+12, { size:11, ls:'14%', fill:dim }));
    b3.push(T(r.model, 1100, ry+30, { size:12, fill:fg }));
    b3.push({ command:'frame.create', params:{ name:'btn-'+r.name, x:1232, y:ry+18, width:150, height:40, props:{ fill:r.inv?VOID:'none', stroke:r.inv?VOID:HAIR, strokeWeight:1, cornerRadius:0 } } });
    b3.push(T(r.btn, 1246, ry+30, { size:11, weight:600, ls:'14%', fill:fg }));
    b3.push(R(48, ry+76, 1344, 1, r.inv ? HAIR : HAIR_FAINT));
    ry += 76;
  }
  b3.push(T('SEMUA ANGKA DI HALAMAN INI DATA DEMO. BACKEND BELUM MENYEDIAKAN METRICS/USAGE', 48, 800, { size:11, ls:'12%', fill:INK_FAINT }));
  b3.push(T('DESIGN · IKEDA DATAMATICS', 1180, 800, { size:11, ls:'12%', fill:INK_FAINT }));
  console.log('B3:', (await batch(b3, 'Gatewhy pool rows')).slice(0,2500));

  await sleep(2000);
  const docRes = await request('tools/call', { name:'inspect_document', arguments:{ depth:2 } });
  console.log('DOC:', textOf(docRes).slice(0,2500));
  const shotRes = await request('tools/call', { name:'screenshot', arguments:{ maxSize:1200 } });
  console.log('SCREENSHOT chars:', textOf(shotRes).length);
  p.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try{p.kill();}catch{} process.exit(1); });
setTimeout(()=>{ console.log('GLOBAL TIMEOUT'); try{p.kill();}catch{} process.exit(2); }, 300000);
