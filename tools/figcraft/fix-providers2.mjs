import { makeClient, joinLive } from './build-lib.mjs';

const client = makeClient(47000);
const { run, sleep, tool, nodeField } = client;
const FRAME_ID = 137438953474;
const PAGE_ID = 137438953473;

(async () => {
  await joinLive(client);
  console.log('SELECT PAGE:', (await run('page.select', { id: PAGE_ID })).slice(0, 120));
  await sleep(800);

  const docTxt = await tool('inspect_document', { depth: 2 });
  const texts = [];
  const rects = [];
  try {
    const j = JSON.parse(docTxt);
    const walk = (n) => {
      if (n.type === 'TEXT' && n.characters && n.characters.startsWith('PROVIDER BARU')) texts.push(n);
      if (n.type === 'RECTANGLE' && n.y === 148) rects.push(n);
      for (const ch of (n.children || [])) walk(ch);
    };
    for (const pg of (j.pages || [])) walk(pg);
  } catch (e) { console.log('PARSEFAIL', e.message); }
  console.log('TEXTS:', JSON.stringify(texts.map(t => ({ id: t.id, x: t.x, w: t.width }))));
  console.log('RECTS y=148:', JSON.stringify(rects.map(r => ({ id: r.id, x: r.x, w: r.width }))));

  if (texts.length && rects.length) {
    const t = texts[0];
    // target button rect: the one near the text (x 1196 originally -> now maybe shifted). Pick rect whose x in [1100,1250] and y=148.
    const btn = rects.find(r => r.x > 1000) || rects[rects.length - 1];
    const newW = Math.round(t.width) + 28;
    console.log('BTN RECT:', btn.id, 'x=', btn.x, 'w=', btn.width, '-> newW=', newW);
    console.log('BTN WIDTH SET:', (await run('node.set', { ids: [btn.id], width: newW })).slice(0, 150));
    const rightEdge = 1392;
    console.log('BTN MOVE:', (await run('transform.moveTo', { ids: [btn.id], x: rightEdge - newW, y: btn.y })).slice(0, 120));
    console.log('TEXT MOVE:', (await run('transform.moveTo', { ids: [t.id], x: rightEdge - newW + 14, y: t.y })).slice(0, 120));
  }
  await sleep(600);
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-providers.png';
  console.log('EXPORT:', (await run('file.export', { ids: [FRAME_ID], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 240000);
