import { makeClient, joinLive, builder, shell, footer, makePageAndFrame, VOID, LUMIN, INK_DIM, INK_FAINT, HAIR, HAIR_DIM, HAIR_FAINT } from './build-lib.mjs';

const client = makeClient(32000);
const { run, sleep, nodeField, tool } = client;

(async () => {
  await joinLive(client);
  const { pageId, frameId } = await makePageAndFrame(client, 'Gatewhy — Pool', 'Gatewhy — Pool (1440)');
  const b = builder(client, frameId);
  await shell(b, 'POOL');

  // Heading block
  await b.text('KEY POOL', 48, 148, { size: 56, weight: 600 });
  await b.text('Kelola key upstream: nama, bobot seleksi, dan status. Tulis apa adanya: cooldown dengan sisanya, retire dengan alasannya.', 48, 228, { size: 13, fill: INK_DIM, w: 620 });
  await b.text('BACKEND: ADMIN API BELUM ADA · ROADMAP TAHAP 4', 48, 296, { size: 11, ls: '18%', fill: INK_FAINT });

  // Action bar
  await b.inputBox(880, 148, 300, 40, 'Cari nama key…');
  await b.button(1196, 148, 196, 'TAMBAH KEY · SEGERA', {});
  await b.text('PENCARIAN LOKAL DI BROWSER. TAMBAH/EDIT KEY MENUNGGU ADMIN API (TAHAP 4).', 880, 200, { size: 11, ls: '14%', fill: INK_FAINT });

  // Section heading + rule
  await b.text('SEMUA KEY', 48, 252, { size: 15, weight: 600, ls: '30%' });
  await b.text('4 KEY · 2 SEHAT · 1 COOLDOWN · 1 RETIRE', 760, 258, { size: 11, ls: '18%', fill: INK_FAINT });
  await b.rect(48, 282, 1344, 1, { fill: HAIR });

  // Column headers
  const cols = [['NAMA KEY', 62], ['BOBOT', 430], ['STATUS', 540], ['JENDELA', 880], ['MODEL UPSTREAM', 1035], ['AKSI', 1232]];
  for (const [t, x] of cols) await b.text(t, x, 296, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.rect(48, 320, 1344, 1, { fill: HAIR_FAINT });

  // Rows (same demo data as homepage, values adjusted for 130px winbar)
  const rows = [
    { name: 'dahl-primary', mask: 'sk-…a1b8 · HASH 9F2C…77', weight: '1', status: 'AKTIF', why: '2.148 request · tanpa insiden 24 jam', win: 130, winText: 'SIAGA PENUH', alias: 'ALIAS · DEEPSEEK-UNCEN', model: 'deepseek-ai/DeepSeek-V4-Flash-0731', btn: 'PERIKSA · SEGERA', dashed: false, inverted: false, enabled: false },
    { name: 'backup-eu', mask: 'sk-…e44d · HASH 41AB…02', weight: '2', status: 'COOLDOWN  [BARU 09:41]', why: '429 terakhir 09:41 · 42 dtk tersisa · berikut 120 dtk bila berulang', win: 91, winText: '42 / 60 DTK', alias: 'ALIAS · MINIMAX-M2.7', model: 'MiniMaxAI/MiniMax-M2.7', btn: 'PERIKSA · SEGERA', dashed: true, inverted: false, enabled: false },
    { name: 'legacy-key', mask: 'sk-…9f2c · HASH B7E0…19', weight: '1', status: 'RETIRE', why: '401 dari upstream, key kemungkinan dicabut · kembali otomatis 18:24 lagi', win: 80, winText: '18:24 / 30:00 MNT', alias: 'ALIAS · GLM-UNCEN', model: 'zai-org/GLM-5.3-Flash', btn: 'PERIKSA KEY', dashed: false, inverted: true, enabled: true },
    { name: 'local-vllm', mask: 'sk-…0000 · HASH 00C1…D4', weight: '1', status: 'BELUM TERDAFTAR', why: 'Terdeteksi lokal di config: deployment vLLM belum masuk pool produksi', win: 0, winText: 'TIDAK ADA JENDELA', alias: 'ALIAS · —', model: 'local/Qwen3-32B', btn: 'DAFTARKAN · SEGERA', dashed: false, inverted: false, enabled: false },
  ];
  let ry = 336;
  for (const r of rows) {
    const fg = r.inverted ? VOID : LUMIN;
    const dim = r.inverted ? '#4D4D4D' : INK_FAINT;
    if (r.inverted) await b.rect(48, ry - 6, 1344, 74, { fill: LUMIN });
    await b.text(r.name, 62, ry + 2, { size: 16, weight: 600, ls: '6%', fill: fg });
    await b.text(r.mask, 62, ry + 26, { size: 11, ls: '14%', fill: dim });
    await b.text(r.weight, 430, ry + 4, { size: 16, fill: fg });
    await b.text(r.status, 540, ry + 2, { size: 13, weight: 600, ls: '14%', fill: fg });
    await b.text(r.why, 540, ry + 26, { size: 11, ls: '2%', fill: dim, w: 300 });
    // winbar: track outline 880..1010, fill per residual
    await b.rect(880, ry + 10, 130, 10, { stroke: r.inverted ? VOID : (r.dashed ? '#737373' : '#737373'), fill: 'none', ...(r.dashed ? { dashes: [6, 4] } : {}) });
    if (r.win > 0) await b.rect(880, ry + 10, r.win, 10, { fill: fg });
    await b.text(r.winText, 880, ry + 28, { size: 11, ls: '16%', fill: dim });
    await b.text(r.alias, 1035, ry + 2, { size: 11, ls: '16%', fill: dim });
    await b.text(r.model, 1035, ry + 20, { size: 12, fill: fg, w: 185 });
    // action button (created last → on top)
    const btnX = r.btn.length > 14 ? 1228 : 1232;
    const btnW = r.btn.length > 14 ? 164 : 150;
    await b.rect(btnX, ry + 6, btnW, 40, { stroke: r.inverted ? VOID : HAIR, fill: r.inverted ? LUMIN : VOID });
    await b.text(r.btn, btnX + 14, ry + 19, { size: 11, ls: '20%', weight: 600, fill: fg });
    // row separator
    await b.rect(48, ry + 62, 1344, 1, { fill: r.inverted ? VOID : HAIR_FAINT });
    ry += 76;
  }

  // Form panel: tambah/edit key (disabled demo)
  const fy = 672;
  await b.rect(48, fy, 1344, 430, { stroke: HAIR });
  await b.text('TAMBAH / EDIT KEY', 62, fy + 14, { size: 11, ls: '24%', fill: INK_DIM });
  const formRight = await b.text('MENUNGGU ADMIN API · TAHAP 4', 1100, fy + 14, { size: 11, ls: '24%', fill: INK_DIM });
  await b.rect(48, fy + 40, 1344, 1, { fill: HAIR_FAINT });
  const fields = [
    ['NAMA KEY', 'nama-key (mis. backup-eu)'],
    ['SECRET KEY', 'sk-… (tidak pernah ditampilkan kembali)'],
    ['BOBOT', '1'],
    ['ALIAS MODEL', 'pilih alias…'],
  ];
  let fx = 62, fy2 = fy + 62;
  for (let i = 0; i < fields.length; i++) {
    const [label, ph] = fields[i];
    const col = i % 2, rowI = Math.floor(i / 2);
    const x = col === 0 ? 62 : 720;
    const y = fy + 62 + rowI * 108;
    await b.text(label, x, y, { size: 11, ls: '18%', fill: INK_DIM });
    await b.inputBox(x, y + 22, 610, 44, ph, i === 1 ? 'sk-…••••••••' : null);
    if (i === 1) await b.text('DIKIRIM SEKALI · DISIMPAN HASH', x, y + 78, { size: 11, ls: '14%', fill: INK_FAINT });
  }
  await b.button(62, fy + 316, 220, 'SIMPAN · SEGERA', {});
  await b.button(298, fy + 316, 180, 'BATAL', {});
  await b.text('Form ini pratinjau saja: backend belum punya Admin API, jadi tidak ada yang tersimpan.', 62, fy + 372, { size: 11, fill: INK_FAINT, w: 800 });
  if (formRight) await b.rightAlign(formRight, 1378);

  await footer(b);
  await b.finish();

  const frameTxt = await tool('get_node', { id: frameId, depth: 1 });
  try { const j = JSON.parse(frameTxt); console.log('FRAME CHILDREN:', (j.children || []).length, 'h=', j.height); } catch { console.log('FRAME PARSEFAIL'); }
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-pool.png';
  console.log('EXPORT:', (await run('file.export', { ids: [frameId], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  console.log('PAGE_ID:', pageId, 'FRAME_ID:', frameId);
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 300000);
