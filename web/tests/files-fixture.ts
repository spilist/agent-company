import { copyFile, mkdir, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';

export async function fileFixture(directory: string) {
  const source = join(directory, 'source'); await mkdir(join(source, 'nested'), { recursive: true });
  const picture = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAusB9Wl6kN8AAAAASUVORK5CYII=', 'base64');
  await writeFile(join(directory, 'report.md'), '# Original fixture report\n\nThis report is an exact-file exposure.\n\n[Private sibling](private.jsonl)');
  await writeFile(join(directory, 'private.jsonl'), 'PRIVATE-SENTINEL');
  await writeFile(join(directory, 'picture.png'), picture); await writeFile(join(source, 'image.png'), picture);
  await writeFile(join(source, 'nested/code.ts'), 'export const observed = "original";\n');
  await writeFile(join(source, 'relative.md'), '# Relative report\n\n[Code](nested/code.ts)\n\n![Local](image.png)\n\n[Section](#section)\n\n## Section\n\n<script>window.unsafeFile = true</script>\n\n[Unsafe](javascript:alert(1))\n\n![Remote](https://foreign.invalid/image.png)');
  for (const suffix of ['html', 'svg']) await writeFile(join(source, `active.${suffix}`), '<script>window.unsafeFile = true</script>');
  await writeFile(join(source, 'unknown.bin'), Buffer.from([0, 1, 2, 255]));
  const samples = 12 * 8000; const wav = Buffer.alloc(44 + samples * 2);
  wav.write('RIFF'); wav.writeUInt32LE(wav.length - 8, 4); wav.write('WAVEfmt ', 8); wav.writeUInt32LE(16, 16);
  wav.writeUInt16LE(1, 20); wav.writeUInt16LE(1, 22); wav.writeUInt32LE(8000, 24); wav.writeUInt32LE(16000, 28);
  wav.writeUInt16LE(2, 32); wav.writeUInt16LE(16, 34); wav.write('data', 36); wav.writeUInt32LE(samples * 2, 40);
  for (let i = 0; i < samples; i++) wav.writeInt16LE(Math.round(Math.sin(i * Math.PI * 440 / 4000) * 1000), 44 + i * 2);
  await writeFile(join(source, 'seek.wav'), wav); await copyFile(resolve('tests/fixtures/seek.webm'), join(source, 'seek.webm'));
  const objects = ['<< /Type /Catalog /Pages 2 0 R >>', '<< /Type /Pages /Kids [3 0 R] /Count 1 >>', '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Resources << >> /Contents 4 0 R >>', '<< /Length 0 >>\nstream\n\nendstream'];
  let pdf = '%PDF-1.4\n'; const offsets = [0];
  objects.forEach((object, i) => { offsets.push(pdf.length); pdf += `${i + 1} 0 obj\n${object}\nendobj\n`; });
  const xref = pdf.length; pdf += `xref\n0 5\n0000000000 65535 f \n${offsets.slice(1).map(n => `${String(n).padStart(10, '0')} 00000 n \n`).join('')}trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  await writeFile(join(source, 'page.pdf'), pdf);
  return { host: 'Browser fixture host', roots: [
    { id: 'report', label: 'Exact report', path: join(directory, 'report.md') },
    { id: 'picture', label: 'Exact screenshot', path: join(directory, 'picture.png') },
    { id: 'source', label: 'Source files', path: source },
  ] };
}
