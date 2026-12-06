// Shared helpers for building Gatewhy pages in FigCraft (Ikeda Datamatics world).
// All layers are created on the current page, then reparented into the page frame.
import { spawn } from 'child_process';

export const CLI = 'C:\\Program Files\\ArtCraft\\FigCraft\\figcraft-cli.exe';
export const LINK = 'figcraft://join?host=192.168.1.7:47900&file=local&token=local-3d6e5950c85';
export const FONT = 'IBM Plex Mono';
export const VOID = '#000000', LUMIN = '#FFFFFF';
export const INK_DIM = '#B8B8B8', INK_FAINT = '#8C8C8C';
export const HAIR = '#E6E6E6', HAIR_DIM = '#737373', HAIR_FAINT = '#2E2E2E';

export function makeClient(startId = 30000) {
  const p = spawn(CLI, ['mcp', '--headless', '--automation-allow-server', 'ws://192.168.1.7:47900',
    '--automation-read-root', 'D:\\Project Web\\gatewhy', '--automation-write-root', 'D:\\Project Web\\gatewhy'],
    { stdio: ['pipe', 'pipe', 'pipe'] });
  let buf = '', idSeq = startId;
  const pending = new Map();
  const send = o => p.stdin.write(JSON.stringify(o) + '\n');
  const request = (method, params) => { const id = ++idSeq; return new Promise((res, rej) => { pending.set(id, { res, rej }); send({ jsonrpc: '2.0', id, method, params }); }); };
  p.stderr.on('data', () => {});
  p.stdout.on('data', d => {
    buf += d.toString();
    let i;
    while ((i = buf.indexOf('\n')) >= 0) {
      const line = buf.slice(0, i); buf = buf.slice(i + 1);
      if (!line.trim()) continue;
      let j; try { j = JSON.parse(line); } catch { continue; }
      if (j.id && pending.has(j.id)) { const { res, rej } = pending.get(j.id); pending.delete(j.id); j.error ? rej(new Error(JSON.stringify(j.error))) : res(j.result); }
    }
  });
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const textOf = result => {
    if (!result) return '';
    if (Array.isArray(result.content)) return result.content.map(c => c.text || '').join('\n');
    return JSON.stringify(result);
  };
  const run = async (command, params = {}) => textOf(await request('tools/call', { name: 'run_command', arguments: { command, params } }));
  const tool = async (name, args) => textOf(await request('tools/call', { name, arguments: args }));
  const nodeField = async (id, field) => { try { const j = JSON.parse(await tool('get_node', { id, depth: 0 })); return j[field]; } catch { return null; } };
  return { p, request, send, sleep, run, tool, nodeField,
    kill() { try { p.kill(); } catch {} } };
}

export async function joinLive(client) {
  await client.request('initialize', { protocolVersion: '2024-11-05', capabilities: {}, clientInfo: { name: 'gatewhy-agent', version: '0.1' } });
  client.send({ jsonrpc: '2.0', method: 'notifications/initialized' });
  await client.run('collab.join', { link: LINK });
  await client.sleep(4000);
}

// Layer-collecting builder bound to one page frame. Call frameInto(pageId) first.
export function builder(client, frameId) {
  const ids = [];
  const parseId = txt => { try { const j = JSON.parse(txt); return j.id || (j.ids && j.ids[0]) || null; } catch { return null; } };
  async function text(chars, x, y, o = {}) {
    const params = { characters: chars, x, y, props: { fontFamily: FONT, fontSize: o.size || 12, fill: o.fill || LUMIN,
      ...(o.weight ? { fontWeight: o.weight } : {}), ...(o.ls ? { letterSpacing: o.ls } : {}),
      ...(o.w ? { textAutoResize: 'height' } : {}) } };
    if (o.w) params.width = o.w;
    const res = await client.run('text.create', params);
    const id = parseId(res);
    if (id) ids.push(id); else console.log('TEXT FAIL', chars.slice(0, 40), res.slice(0, 160));
    return id;
  }
  async function rect(x, y, w, h, o = {}) {
    const props = { fill: o.fill || VOID, cornerRadius: 0 };
    if (o.stroke) { props.stroke = o.stroke; props.strokeWeight = o.strokeWeight || 1; }
    if (o.dashes) props.dashes = o.dashes;
    const res = await client.run('node.create', { type: 'rectangle', x, y, width: w, height: h, props });
    const id = parseId(res);
    if (id) ids.push(id); else console.log('RECT FAIL', res.slice(0, 160));
    return id;
  }
  // Bordered single-line input box: outline rect + placeholder text + (optional) value text
  async function inputBox(x, y, w, h, placeholder, value = null, o = {}) {
    await rect(x, y, w, h, { stroke: o.stroke || HAIR_DIM });
    if (value != null) await text(value, x + 12, y + Math.round(h / 2) - 7, { size: o.size || 12, fill: o.vfill || LUMIN, ls: o.ls, weight: o.weight });
    else await text(placeholder, x + 12, y + Math.round(h / 2) - 7, { size: o.size || 12, fill: INK_FAINT, ls: o.ls });
  }
  async function button(x, y, w, label, o = {}) {
    const h = o.h || 40;
    await rect(x, y, w, h, { stroke: o.stroke || HAIR, fill: o.fill || VOID });
    const tid = await text(label, x + 14, y + Math.round(h / 2) - 7, { size: 11, ls: '20%', fill: o.tfill || LUMIN, weight: 600 });
    return tid;
  }
  async function rightAlign(id, rightEdge) {
    if (!id) return 'SKIP';
    const w = await client.nodeField(id, 'width');
    const y = await client.nodeField(id, 'y');
    if (w != null && y != null) return client.run('transform.moveTo', { ids: [id], x: Math.round(rightEdge - w), y });
    return 'SKIP';
  }
  async function finish() {
    console.log('LAYERS:', ids.length);
    if (ids.length) console.log('REPARENT:', (await client.run('node.reparent', { ids, parent: frameId })).slice(0, 200));
    await client.sleep(800);
  }
  return { text, rect, inputBox, button, rightAlign, finish, ids };
}

// Standard Operate shell identical on every page; activeNav = 'RINGKASAN'|'POOL'|'MODEL'|'LOG'|'PENGATURAN'
// opts.aggregate: status strip shows provider/model aggregates (scale mockups) instead of the single current upstream.
export async function shell(b, activeNav, opts = {}) {
  const NAV = ['RINGKASAN', 'POOL', 'MODEL', 'LOG', 'PENGATURAN'];
  await b.text('GATEWHY', 48, 20, { size: 18, weight: 600, ls: '34%' });
  await b.text('AI GATEWAY · 127.0.0.1:8080', 48, 46, { size: 11, ls: '22%', fill: INK_FAINT });
  await b.rect(48, 66, 1344, 1, { fill: HAIR });
  const navX = { RINGKASAN: 902, POOL: 1042, MODEL: 1122, LOG: 1222, PENGATURAN: 1282 };
  const navW = { RINGKASAN: 122, POOL: 62, MODEL: 82, LOG: 42, PENGATURAN: 112 };
  // geometry measured from homepage render: RINGKASAN block 902..1024; labels centered-ish
  const labelX = { RINGKASAN: 918, POOL: 1060, MODEL: 1140, LOG: 1240, PENGATURAN: 1300 };
  if (activeNav === 'RINGKASAN') await b.rect(902, 0, 122, 66, { fill: LUMIN });
  const labelFill = n => (n === activeNav ? VOID : LUMIN);
  for (const n of NAV) {
    if (n === activeNav && n !== 'RINGKASAN') {
      // underlined active item: white block bottom strip under label zone (homepage only inverts first; keep others text-bold + underline rule)
      await b.rect(navX[n], 52, navW[n], 2, { fill: LUMIN });
      await b.text(n, labelX[n], 26, { size: 12, ls: '20%', fill: LUMIN, weight: 600 });
    } else if (n === 'RINGKASAN') {
      await b.text(n, labelX[n], 26, { size: 12, ls: '20%', fill: labelFill(n) });
    } else {
      await b.text(n, labelX[n], 26, { size: 12, ls: '20%' });
    }
  }
  await b.text('■ GATEWAY OK · /healthz 200', 48, 82, { size: 12, ls: '14%' });
  if (opts.aggregate) {
    await b.text('12 PROVIDER · 38 MODEL', 352, 82, { size: 12, ls: '14%', fill: INK_DIM });
    await b.text('POOL 9/12 SEHAT', 640, 82, { size: 12, ls: '14%', fill: INK_DIM });
  } else {
    await b.text('POOL 2/3 KEY SEHAT', 352, 82, { size: 12, ls: '14%', fill: INK_DIM });
    await b.text('UPSTREAM INFERENCE.DAHL.GLOBAL', 560, 82, { size: 12, ls: '14%', fill: INK_DIM });
  }
  await b.text('UTC --:--:--', 1264, 82, { size: 12, ls: '14%', fill: INK_FAINT });
  await b.rect(48, 108, 1344, 1, { fill: HAIR_FAINT });
}

export async function footer(b, demoText = 'SEMUA ANGKA DI HALAMAN INI DATA DEMO. BACKEND BELUM MENYEDIAKAN METRICS/USAGE') {
  await b.text(demoText, 48, 1370, { size: 11, ls: '16%', fill: INK_FAINT });
  await b.text('DESIGN · IKEDA DATAMATICS', 1180, 1370, { size: 11, ls: '16%', fill: INK_FAINT });
  await b.rect(48, 1352, 1344, 1, { fill: HAIR });
}

export async function makePageAndFrame(client, pageName, frameName, height = 1424) {
  const addRes = await client.run('page.add', { name: pageName });
  console.log('PAGE ADD', pageName, ':', addRes.slice(0, 200));
  let pageId = null;
  try { const j = JSON.parse(addRes); pageId = j.id || (j.ids && j.ids[0]); } catch {}
  await client.sleep(800);
  console.log('PAGE SELECT:', (await client.run('page.select', { id: pageId })).slice(0, 120));
  await client.sleep(600);
  const fr = await client.run('frame.create', { name: frameName, x: 0, y: 0, width: 1440, height,
    props: { fill: VOID, cornerRadius: 0 } });
  console.log('FRAME CREATE:', fr.slice(0, 250));
  let frameId = null;
  try { const j = JSON.parse(fr); frameId = j.id || (j.ids && j.ids[0]); } catch {}
  await client.sleep(600);
  return { pageId, frameId };
}
