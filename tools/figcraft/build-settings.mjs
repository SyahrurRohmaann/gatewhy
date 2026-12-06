import { makeClient, joinLive, builder, shell, footer, makePageAndFrame, VOID, LUMIN, INK_DIM, INK_FAINT, HAIR, HAIR_DIM, HAIR_FAINT } from './build-lib.mjs';

const client = makeClient(42500);
const { run, sleep, tool } = client;

(async () => {
  await joinLive(client);
  const { pageId, frameId } = await makePageAndFrame(client, 'Gatewhy — Pengaturan', 'Gatewhy — Pengaturan (1440)');
  const b = builder(client, frameId);
  await shell(b, 'PENGATURAN');

  // Heading
  await b.text('PENGATURAN', 48, 148, { size: 56, weight: 600 });
  await b.text('Sumber kebenaran hari ini adalah config.toml di disk + hot reload. Halaman ini membaca nilainya; menulisnya menunggu Admin API (tahap 4).', 48, 228, { size: 13, fill: INK_DIM, w: 700 });

  // Left column: server + upstream
  const lx = 48, lw = 652;
  let y = 300;
  await b.text('SERVER', lx, y, { size: 15, weight: 600, ls: '30%' });
  await b.rect(lx, y + 24, lw, 1, { fill: HAIR });
  y += 44;
  const serverFields = [
    ['Host bind', '127.0.0.1', 'perubahan butuh restart'],
    ['Port', '8080', 'perubahan butuh restart'],
    ['Batas body', '16 MiB', 'layer + handler (tahap 1: tunggal)'],
  ];
  for (const [label, val, note] of serverFields) {
    await b.text(label.toUpperCase(), lx, y, { size: 11, ls: '18%', fill: INK_DIM });
    await b.inputBox(lx, y + 20, lw, 44, '', val, {});
    await b.text(note, lx, y + 72, { size: 11, fill: INK_FAINT });
    y += 104;
  }

  y += 12;
  await b.text('UPSTREAM', lx, y, { size: 15, weight: 600, ls: '30%' });
  await b.rect(lx, y + 24, lw, 1, { fill: HAIR });
  y += 44;
  const upFields = [
    ['Base URL', 'https://inference.dahl.global', 'satu upstream bersama semua alias'],
    ['Timeout sambung', '15 dtk', 'client dibangun ulang saat reload (tahap 1)'],
    ['Timeout request', '180 dtk', 'client dibangun ulang saat reload (tahap 1)'],
  ];
  for (const [label, val, note] of upFields) {
    await b.text(label.toUpperCase(), lx, y, { size: 11, ls: '18%', fill: INK_DIM });
    await b.inputBox(lx, y + 20, lw, 44, '', val, {});
    await b.text(note, lx, y + 72, { size: 11, fill: INK_FAINT });
    y += 104;
  }

  // Right column: routing + health + hot reload note
  const rx = 740, rw = 652;
  let ry = 300;
  await b.text('ROUTING & RETRY', rx, ry, { size: 15, weight: 600, ls: '30%' });
  await b.rect(rx, ry + 24, rw, 1, { fill: HAIR });
  ry += 44;
  const routeFields = [
    ['Retry maks.', '3 attempt', '1 + max_retries per request'],
    ['Cooldown 429', '60 → 120 → 240 → 300 dtk', 'tangga tetap, belum hormati Retry-After'],
    ['Retire 401/402/403', '30 menit', 'kembali otomatis setelah jendela lewat'],
  ];
  for (const [label, val, note] of routeFields) {
    await b.text(label.toUpperCase(), rx, ry, { size: 11, ls: '18%', fill: INK_DIM });
    await b.inputBox(rx, ry + 20, rw, 44, '', val, {});
    await b.text(note, rx, ry + 72, { size: 11, fill: INK_FAINT });
    ry += 104;
  }

  ry += 12;
  await b.text('HEALTH & HOT RELOAD', rx, ry, { size: 15, weight: 600, ls: '30%' });
  await b.rect(rx, ry + 24, rw, 1, { fill: HAIR });
  ry += 44;
  const healthFields = [
    ['Probe interval', '10 dtk', 'GET /healthz upstream berkala'],
    ['Hot reload', 'aktif · notify', 'config buruk: versi lama tetap dipakai'],
  ];
  for (const [label, val, note] of healthFields) {
    await b.text(label.toUpperCase(), rx, ry, { size: 11, ls: '18%', fill: INK_DIM });
    await b.inputBox(rx, ry + 20, rw, 44, '', val, {});
    await b.text(note, rx, ry + 72, { size: 11, fill: INK_FAINT });
    ry += 104;
  }

  // Save bar
  const sy = 1220;
  await b.rect(48, sy, 1344, 1, { fill: HAIR_FAINT });
  await b.button(48, sy + 24, 220, 'SIMPAN · SEGERA', {});
  await b.button(284, sy + 24, 180, 'MUAT ULANG', {});
  await b.text('Form ini pratinjau baca-saja. Perubahan nyata hari ini: edit config.toml, gateway reload otomatis (notify). Nilai secret tidak pernah ditampilkan.', 48, sy + 78, { size: 11, fill: INK_FAINT, w: 1000 });

  await footer(b, 'NILAI DI HALAMAN INI MENCERMINKAN CONFIG SAAT INI. MENULIS MENUNGGU ADMIN API (TAHAP 4).');
  await b.finish();

  const frameTxt = await tool('get_node', { id: frameId, depth: 1 });
  try { const j = JSON.parse(frameTxt); console.log('FRAME CHILDREN:', (j.children || []).length, 'h=', j.height); } catch { console.log('FRAME PARSEFAIL'); }
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-settings.png';
  console.log('EXPORT:', (await run('file.export', { ids: [frameId], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  console.log('PAGE_ID:', pageId, 'FRAME_ID:', frameId);
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 300000);
