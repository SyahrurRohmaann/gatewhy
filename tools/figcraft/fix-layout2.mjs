import { spawn } from 'child_process';
const CLI = 'C:\\Program Files\\ArtCraft\\FigCraft\\figcraft-cli.exe';
const p = spawn(CLI, ['mcp','--headless','--automation-allow-server','ws://192.168.1.7:47900','--automation-read-root','D:\\Project Web\\gatewhy','--automation-write-root','D:\\Project Web\\gatewhy'], { stdio: ['pipe','pipe','pipe'] });
let buf = '', idSeq = 21000, pending = new Map();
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
async function nodeField(id, field){
  try { const j = JSON.parse(await tool('get_node', { id, depth:0 })); return j[field]; } catch { return 'ERR'; }
}
const FRAME_ID = 21474836488;
const PAGE2_ID = 21474836481;
const SINE = 38654705686, CAP_BAR = 38654705690, CAP_SINE = 38654705691;
const WIN = [
  { track:21474836497, fill:21474836498, fillW:130 },
  { track:21474836510, fill:21474836511, fillW:91 },
  { track:21474836524, fill:21474836525, fillW:80 },
  { track:21474836537, fill:null, fillW:0 },
];
const ALIAS_COL = [
  { label:21474836500, model:21474836501 },
  { label:21474836513, model:21474836514 },
  { label:21474836527, model:21474836528 },
  { label:21474836539, model:21474836540 },
];
const BTN4_FRAME = 21474836541;
(async () => {
  await request('initialize', { protocolVersion:'2024-11-05', capabilities:{}, clientInfo:{name:'gatewhy-agent',version:'0.1'} });
  send({ jsonrpc:'2.0', method:'notifications/initialized' });
  await run('collab.join', { link:'figcraft://join?host=192.168.1.7:47900&file=local&token=local-3d6e5950c85' });
  await sleep(4000);
  console.log('SELECT PAGE2:', (await run('page.select', { id: PAGE2_ID })).slice(0,120));

  // Probe: does node.set width resize?
  console.log('PROBE SET WIDTH track1:', (await run('node.set', { ids:[WIN[0].track], width:130 })).slice(0,200));
  console.log('PROBE track1 width now:', await nodeField(WIN[0].track, 'width'));
  await sleep(300);

  // Winbars: tracks 130 wide, fills scaled
  for (const w of WIN) {
    console.log('WIN TRACK', w.track, (await run('node.set', { ids:[w.track], width:130 })).slice(0,120), '-> w=', await nodeField(w.track,'width'));
    if (w.fill) console.log('WIN FILL', w.fill, (await run('node.set', { ids:[w.fill], width:w.fillW })).slice(0,120), '-> w=', await nodeField(w.fill,'width'));
    await sleep(200);
  }

  // Alias column -> x=1035; model texts wrap within 185px
  for (const c of ALIAS_COL) {
    const ly = await nodeField(c.label,'y'), my = await nodeField(c.model,'y');
    console.log('ALIAS label', c.label, (await run('transform.moveTo', { ids:[c.label], x:1035, y:ly })).slice(0,100));
    console.log('MODEL move', c.model, (await run('transform.moveTo', { ids:[c.model], x:1035, y:my })).slice(0,100));
    console.log('MODEL width', c.model, (await run('node.set', { ids:[c.model], width:185, textAutoResize:'height' })).slice(0,150),
      '-> w=', await nodeField(c.model,'width'), 'h=', await nodeField(c.model,'height'));
    await sleep(200);
  }

  // DAFTARKAN button: shift left 4px + widen to 164
  console.log('BTN4 MOVE:', (await run('transform.moveTo', { ids:[BTN4_FRAME], x:1228, y:724 })).slice(0,120));
  console.log('BTN4 WIDTH:', (await run('node.set', { ids:[BTN4_FRAME], width:164 })).slice(0,150), '-> w=', await nodeField(BTN4_FRAME,'width'));

  // Sine up 4px so its bottom stays inside panel (bottom 384)
  console.log('SINE MOVE:', (await run('transform.moveTo', { ids:[SINE], x:696, y:204 })).slice(0,120));

  // Caption strip: black rect inside panel bottom, captions on top of it
  const rectRes = await run('node.create', { type:'rectangle', x:641, y:363, width:750, height:21, props:{ fill:'#000000' }, name:'caption-strip' });
  console.log('STRIP CREATE:', rectRes.slice(0,300));
  let stripId = null;
  try { const j = JSON.parse(rectRes); stripId = j.id || (j.ids && j.ids[0]); } catch {}
  if (stripId) {
    console.log('STRIP REPARENT:', (await run('node.reparent', { ids:[stripId], parent:FRAME_ID })).slice(0,150));
  }
  console.log('CAP BAR MOVE:', (await run('transform.moveTo', { ids:[CAP_BAR], x:656, y:368 })).slice(0,120));
  console.log('CAP SINE MOVE:', (await run('transform.moveTo', { ids:[CAP_SINE], x:1180, y:368 })).slice(0,120));
  console.log('CAP REPARENT TOP:', (await run('node.reparent', { ids:[CAP_BAR, CAP_SINE], parent:FRAME_ID })).slice(0,150));
  await sleep(600);

  const OUT = 'D:\\Project Web\\gatewhy\\tools\\figcraft\\gatewhy-frame3.png';
  console.log('EXPORT:', (await run('file.export', { ids:[FRAME_ID], format:'png', scale:1, path:OUT })).slice(0,300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG3_BYTES:', fs.statSync(OUT).size); } catch(e){ console.log('PNG3_MISSING', e.message); }
  p.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try{p.kill();}catch{} process.exit(1); });
setTimeout(()=>{ console.log('TIMEOUT'); try{p.kill();}catch{} process.exit(2); }, 240000);
