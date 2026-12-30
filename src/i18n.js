// Idiomas: el diccionario elegido sobre el español base (las claves que falten se ven en español).
// "auto" sigue el idioma del sistema que reporta el motor. Solo se usa textContent/atributos: un
// archivo de idioma no puede inyectar HTML ni código.
let T = {};
function traducir(idiomas, pref) {
  const codigos = Object.keys(idiomas);
  const quiere = pref && pref !== 'auto' ? [pref] : (navigator.languages || [navigator.language]);
  let elegido = 'es';
  for (const l of quiere) {
    const c = codigos.find(c => c.toLowerCase() === l.toLowerCase())
      || codigos.find(c => c.toLowerCase() === l.split('-')[0].toLowerCase());
    if (c) { elegido = c; break; }
  }
  T = Object.assign({}, idiomas.es, idiomas[elegido]);
  document.documentElement.lang = elegido;
  for (const el of document.querySelectorAll('[data-t]')) el.textContent = tr(el.dataset.t);
  for (const el of document.querySelectorAll('[data-t-title]')) {
    el.title = tr(el.dataset.tTitle);
    el.setAttribute('aria-label', el.title);
  }
  for (const el of document.querySelectorAll('[data-t-ph]')) {
    el.placeholder = tr(el.dataset.tPh);
    el.setAttribute('aria-label', el.placeholder);
  }
}
// tr('clave', a, b): sustituye cada %s en orden.
function tr(clave, ...args) {
  return args.reduce((s, a) => s.replace('%s', a), T[clave] ?? clave);
}
