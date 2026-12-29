const P = {
  all: 'M3 3.500h5v5H3zM10 3.500h5v5h-5zM3 10.500h5v5H3zM10 10.500h5v5h-5z', video: 'M2.500 5h9v8h-9zM11.500 8l4-2.500v7l-4-2.500', audio: 'M7 13.500V4l7-1.500v9M7 13.500a2 2 0 1 1-4 0 2 2 0 0 1 4 0zM14 11.500a2 2 0 1 1-4 0 2 2 0 0 1 4 0z', image: 'M2.500 3.500h13v11h-13zM3 12.500l4-4 3 3 2-2 3 3M11.500 6.500h.01',
  links: 'M7.500 10.500a3 3 0 0 0 4.300 0l2.300-2.300a3 3 0 0 0-4.300-4.300l-.8.8M10.500 7.500a3 3 0 0 0-4.300 0L3.900 9.800a3 3 0 0 0 4.300 4.300l.8-.8',
  phone: 'M5.500 2h7v14h-7zM8.500 13.500h1', tv: 'M2.500 4h13v8.500h-13zM6 15h6', sound: 'M3 7v4h2.500L9 14V4L5.500 7zM11.500 6.500a3.500 3.500 0 0 1 0 5M13.500 4.500a6.500 6.500 0 0 1 0 9', message: 'M2.500 4h13v8.500H8L5 15v-2.500H2.500z', gear: 'M3 5h7M13 5h2M3 13h2M8 13h7M10 5a1.500 1.500 0 1 0 3 0 1.500 1.500 0 0 0-3 0M5 13a1.500 1.500 0 1 0 3 0 1.500 1.500 0 0 0-3 0',
  add: 'M9 3.500v11M3.500 9h11', folder: 'M2.500 14.500v-10h4.500l1.500 2h7v8z', clear: 'M4 5.500h10M7.500 5.500v-2h3v2M5 5.500l.7 9.500h6.600l.7-9.500', go: 'M6 3.500v11l8.500-5.500z', stop: 'M5 5h8v8H5z', hold: 'M6 4v10M12 4v10', x: 'M5 5l8 8M13 5l-8 8', again: 'M14.500 9A5.500 5.500 0 1 1 12.700 5M13 2.500V5.500h-3', ok: 'M3.500 9.500l3.500 3.500 7.500-8',
  sliders: 'M3 4.5h2.5M9.5 4.5h5.5M3 9h6.5M13.5 9h1.5M3 13.5h4.5M11.5 13.5h3.5M5.5 4.5a2 2 0 1 0 4 0 2 2 0 0 0-4 0M9.5 9a2 2 0 1 0 4 0 2 2 0 0 0-4 0M7.5 13.5a2 2 0 1 0 4 0 2 2 0 0 0-4 0',
};
const parse = s => new DOMParser().parseFromString(s.replace('<svg', '<svg xmlns="http://www.w3.org/2000/svg" aria-hidden="true"'), 'image/svg+xml').documentElement;
export const line = k => parse(`<svg class="ic" viewBox="0 0 18 18"><path d="${P[k]}"/></svg>`);
export const win = k => parse(`<svg viewBox="0 0 10 10"><path d="${{ close: 'M1 1l8 8M9 1L1 9', min: 'M1 5h8', max: 'M1 1h8v8H1z' }[k]}"/></svg>`);
