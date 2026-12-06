import { makeClient, joinLive } from './build-lib.mjs';

const client = makeClient(50000);
const { run, sleep, tool } = client;
const FRAME_ID = 150323855362;
const PAGE_ID = 150323855361;

(async () => {
  await joinLive(client);
  console.log('SELECT PAGE:', (await run('page.select', { id: PAGE_ID })).slice(0, 120));
  await sleep(800);
  const docTxt = await tool('inspect_document', { depth: 2 });
  let txt = null;
  const rects = [];
  try {
    const j = JSON.parse(docTxt);
    const walk = (n) => {
      if (n.type === 'TEXT' && n.characters && n.characters.startsWith('NONAKTIFKAN')) txt = n;
      if (n.type === 'RECTANGLE' && n.y === 156) rects.push(n);
      for (const ch of (n.children || [])) walk(ch);
    };
    for (const pg of (j.pages || [])) walk(pg);
  } catch (e) { console.log('PARSEFAIL', e.message); }
  console.log('TXT:', txt && { id: txt.id, x: txt.x, w: txt.width });
  console.log('RECTS:', JSON.stringify(rects.map(r => ({ id: r.id, x: r.x, w: r.width }))));
  if (txt && rects.length > 1) {
    const btn = rects[rects.length - 1];
    const newW = Math.round(txt.width) + 28;
    const rightEdge = 1392;
    console.log('BTN -> newW=', newW, 'x=', rightEdge - newW);
    console.log('WIDTH:', (await run('node.set', { ids: [btn.id], width: newW })).slice(0, 150));
    console.log('BTN MOVE:', (await run('transform.moveTo', { ids: [btn.id], x: rightEdge - newW, y: btn.y })).slice(0, 120));
    console.log('TXT MOVE:', (await run('transform.moveTo', { ids: [txt.id], x: rightEdge - newW + 14, y: txt.y })).slice(0, 120));
  }
  await sleep(600);
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-provider-detail.png';
  console.log('EXPORT:', (await run('file.export', { ids: [frameIdSafe(FRAME_ID)], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  function frameIdSafe(id) { return id; }
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 240000);
