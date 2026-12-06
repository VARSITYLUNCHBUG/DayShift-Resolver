// Draws the app icon and writes assets/DayShiftResolver.ico (for the exe) and assets/icon-64.rgba (for the
// window). Run from the repo root with node when the design changes. The results are checked in, so
// a normal build doesn't need this.
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

// The DayShift mark, in the 48 unit square it was designed on: three painted stripes on a dark tile.
const GROUND = [17, 16, 25];
const LINE = [50, 46, 68];
const BRAND = [255, 141, 195];
const TEXT = [243, 239, 230];
const SAMPLES = 4;
const RADIUS = 12;
const STRIPES = [
  { left: 8, color: BRAND },
  { left: 19, color: TEXT },
  { left: 30, color: BRAND },
];
const WIDTH = 6;
const TOP = 10;
const HEIGHT = 28;
// How far each stripe's top leans right and its bottom left. This matches the wordmark's lean.
const LEAN = 0.17 * HEIGHT;

function inTile(u, v, inset) {
  const radius = RADIUS - inset;
  const dx = Math.max(Math.abs(u - 24) - (24 - RADIUS), 0);
  const dy = Math.max(Math.abs(v - 24) - (24 - RADIUS), 0);
  return Math.abs(u - 24) <= 24 - inset && Math.abs(v - 24) <= 24 - inset && Math.hypot(dx, dy) <= radius;
}

// The colour at a point, or null outside the tile. The border stays at least a pixel wide.
function shade(u, v, size) {
  if (!inTile(u, v, 0)) return null;
  if (!inTile(u, v, Math.max(1, 48 / size))) return LINE;
  if (v >= TOP && v <= TOP + HEIGHT) {
    const shift = LEAN * (1 - (2 * (v - TOP)) / HEIGHT);
    const stripe = STRIPES.find(({ left }) => u >= left + shift && u <= left + shift + WIDTH);
    if (stripe) return stripe.color;
  }
  return GROUND;
}

function draw(size) {
  const pixels = Buffer.alloc(size * size * 4);
  for (let row = 0; row < size; row++) {
    for (let column = 0; column < size; column++) {
      const sum = [0, 0, 0];
      let covered = 0;
      for (let a = 0; a < SAMPLES; a++) {
        for (let b = 0; b < SAMPLES; b++) {
          const u = ((column + (a + 0.5) / SAMPLES) / size) * 48;
          const v = ((row + (b + 0.5) / SAMPLES) / size) * 48;
          const color = shade(u, v, size);
          if (!color) continue;
          covered++;
          for (let channel = 0; channel < 3; channel++) sum[channel] += color[channel];
        }
      }
      const at = (row * size + column) * 4;
      for (let channel = 0; channel < 3; channel++) {
        pixels[at + channel] = covered ? Math.round(sum[channel] / covered) : 0;
      }
      pixels[at + 3] = Math.round((255 * covered) / (SAMPLES * SAMPLES));
    }
  }
  return pixels;
}

const crcTable = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});

function crc(buffer) {
  let c = 0xffffffff;
  for (const byte of buffer) c = crcTable[(c ^ byte) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type), data]);
  const check = Buffer.alloc(4);
  check.writeUInt32BE(crc(body));
  return Buffer.concat([length, body, check]);
}

function png(size, pixels) {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  header[8] = 8;
  header[9] = 6;
  const rows = Buffer.alloc((size * 4 + 1) * size);
  for (let row = 0; row < size; row++) {
    pixels.copy(rows, row * (size * 4 + 1) + 1, row * size * 4, (row + 1) * size * 4);
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', zlib.deflateSync(rows, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

const sizes = [16, 24, 32, 48, 64, 256];
const images = sizes.map((size) => png(size, draw(size)));
const directory = Buffer.alloc(6 + 16 * sizes.length);
directory.writeUInt16LE(1, 2);
directory.writeUInt16LE(sizes.length, 4);
let offset = directory.length;
sizes.forEach((size, index) => {
  const entry = 6 + 16 * index;
  directory[entry] = size === 256 ? 0 : size;
  directory[entry + 1] = size === 256 ? 0 : size;
  directory.writeUInt16LE(1, entry + 4);
  directory.writeUInt16LE(32, entry + 6);
  directory.writeUInt32LE(images[index].length, entry + 8);
  directory.writeUInt32LE(offset, entry + 12);
  offset += images[index].length;
});

const assets = path.join(__dirname, '..', 'assets');
fs.mkdirSync(assets, { recursive: true });
fs.writeFileSync(path.join(assets, 'DayShiftResolver.ico'), Buffer.concat([directory, ...images]));
fs.writeFileSync(path.join(assets, 'icon-64.rgba'), draw(64));

// The same mark for the README and wiki.
const brandDir = path.join(__dirname, '..', 'docs', 'wiki', 'images');
fs.mkdirSync(brandDir, { recursive: true });
fs.writeFileSync(path.join(brandDir, 'logo.png'), png(256, draw(256)));
