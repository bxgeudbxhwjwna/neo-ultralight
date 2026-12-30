/* neo-ultralight's small, dependency-free browser object model. */
(function (g) {
  'use strict';
  const N = g.__neo;
  const hidden = (object, key, value) => Object.defineProperty(object, key, { value, writable: true, configurable: true });
  const prop = (prototype, name, get, set) => Object.defineProperty(prototype, name, { get, set, configurable: true });
  const escape = value => String(value).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  const quote = value => escape(value).replace(/"/g, '&quot;');
  const cssEscape = value => String(value).replace(/[^\w-]/g, c => '\\' + c);
  const voidTags = new Set('area base br col embed hr img input link meta param source track wbr'.split(' '));
  const unescape = value => String(value).replace(/&(?:#(\d+)|#x([\da-f]+)|amp|lt|gt|quot|apos);/gi,
    (_, decimal, hex) => decimal ? String.fromCodePoint(Number(decimal)) : hex ? String.fromCodePoint(parseInt(hex, 16)) : ({ amp: '&', lt: '<', gt: '>', quot: '"', apos: "'" })[_.slice(1, -1).toLowerCase()]);

  class EventTarget {
    constructor() { hidden(this, '__listeners', Object.create(null)); }
    addEventListener(type, callback, options) {
      if (!callback) return;
      const capture = typeof options === 'boolean' ? options : !!(options && options.capture);
      const list = this.__listeners[type] || (this.__listeners[type] = []);
      if (!list.some(item => item.callback === callback && item.capture === capture))
        list.push({ callback, capture, once: !!(options && options.once) });
    }
    removeEventListener(type, callback, options) {
      const capture = typeof options === 'boolean' ? options : !!(options && options.capture);
      const list = this.__listeners[type];
      if (list) this.__listeners[type] = list.filter(item => item.callback !== callback || item.capture !== capture);
    }
    dispatchEvent(event) { return dispatch(this, event); }
  }
  g.EventTarget = EventTarget;

  class Event {
    constructor(type, init = {}) {
      this.type = String(type); this.bubbles = !!init.bubbles; this.cancelable = !!init.cancelable;
      this.composed = !!init.composed; this.defaultPrevented = false; this.eventPhase = 0;
      this.target = null; this.currentTarget = null; this.detail = init.detail;
      this.isTrusted = false; this.timeStamp = N.now();
      hidden(this, '_stopped', false); hidden(this, '_immediate', false);
    }
    preventDefault() { if (this.cancelable) this.defaultPrevented = true; }
    stopPropagation() { this._stopped = true; }
    stopImmediatePropagation() { this._stopped = this._immediate = true; }
    initEvent(type, bubbles, cancelable) { this.type = type; this.bubbles = !!bubbles; this.cancelable = !!cancelable; }
  }
  class CustomEvent extends Event { constructor(type, init = {}) { super(type, init); this.detail = init.detail ?? null; } }
  class UIEvent extends Event { constructor(type, init = {}) { super(type, init); this.view = g; } }
  class MouseEvent extends UIEvent {
    constructor(type, init = {}) {
      super(type, init);
      for (const key of ['clientX', 'clientY', 'screenX', 'screenY', 'button', 'buttons', 'detail'])
        this[key] = Number(init[key] || 0);
      this.pageX = this.clientX; this.pageY = this.clientY;
      for (const key of ['ctrlKey', 'shiftKey', 'altKey', 'metaKey']) this[key] = !!init[key];
      this.relatedTarget = init.relatedTarget || null;
    }
  }
  class KeyboardEvent extends UIEvent {
    constructor(type, init = {}) {
      super(type, init); this.key = init.key || ''; this.code = init.code || '';
      this.keyCode = Number(init.keyCode || init.which || 0); this.which = this.keyCode;
      this.repeat = !!init.repeat; this.isComposing = !!init.isComposing;
      for (const key of ['ctrlKey', 'shiftKey', 'altKey', 'metaKey']) this[key] = !!init[key];
    }
  }
  class InputEvent extends UIEvent { constructor(type, init = {}) { super(type, init); this.data = init.data || null; this.inputType = init.inputType || ''; } }
  class DragEvent extends MouseEvent { constructor(type, init = {}) { super(type, init); this.dataTransfer = init.dataTransfer || new DataTransfer(); } }
  class FocusEvent extends UIEvent { constructor(type, init = {}) { super(type, init); this.relatedTarget = init.relatedTarget || null; } }
  class CompositionEvent extends UIEvent { constructor(type, init = {}) { super(type, init); this.data = init.data || ''; } }
  Object.assign(g, { Event, CustomEvent, UIEvent, MouseEvent, KeyboardEvent, InputEvent, DragEvent, FocusEvent, CompositionEvent });

  function invoke(target, event, capture) {
    const list = (target.__listeners[event.type] || []).slice();
    event.currentTarget = target;
    for (const item of list) {
      if (item.capture !== capture) continue;
      if (item.once) target.removeEventListener(event.type, item.callback, capture);
      try {
        if (typeof item.callback === 'function') item.callback.call(target, event);
        else if (item.callback && typeof item.callback.handleEvent === 'function') item.callback.handleEvent(event);
      } catch (error) { report(error); }
      if (event._immediate) break;
    }
    const handler = target['on' + event.type];
    if (capture === false && typeof handler === 'function' && !event._immediate) {
      try { handler.call(target, event); } catch (error) { report(error); }
    }
  }
  function dispatch(target, event) {
    if (!(event instanceof Event)) throw new TypeError('dispatchEvent expects an Event');
    event.target = target;
    const path = [];
    if (target instanceof Node) {
      for (let node = target.__parent; node; node = node.__parent) path.push(node);
      path.push(g);
    } else if (target !== g) path.push(g);
    for (let i = path.length - 1; i >= 0 && !event._stopped; i--) { event.eventPhase = 1; invoke(path[i], event, true); }
    if (!event._stopped) { event.eventPhase = 2; invoke(target, event, true); }
    if (!event._immediate) { event.eventPhase = 2; invoke(target, event, false); }
    if (event.bubbles) {
      for (const node of path) {
        if (event._stopped) break;
        event.eventPhase = 3; invoke(node, event, false);
      }
    }
    event.eventPhase = 0; event.currentTarget = null;
    return !event.defaultPrevented;
  }
  g.__neo_event = function (id, type, init) {
    const target = id === 0 ? g : id === 1 ? document : (document.getElementById('') && null);
    let node = target;
    if (id !== 0 && id !== 1) node = N.focused() && N.focused().__id === id ? N.focused() : findById(document, id);
    if (!node) return true;
    let event;
    if (/^(mouse|click|contextmenu|dblclick)/.test(type) || type === 'mousedown' || type === 'mouseup')
      event = new MouseEvent(type, Object.assign({ bubbles: true, cancelable: true }, init));
    else if (/^key/.test(type)) event = new KeyboardEvent(type, Object.assign({ bubbles: true, cancelable: true }, init));
    else if (/^composition/.test(type)) event = new CompositionEvent(type, Object.assign({ bubbles: true, cancelable: true }, init));
    else event = new Event(type, Object.assign({ bubbles: true, cancelable: true }, init));
    return dispatch(node, event);
  };
  function findById(node, id) {
    if (node.__id === id) return node;
    for (const child of node.__children || []) { const found = findById(child, id); if (found) return found; }
    return null;
  }
  g.__neo_ready = function () {
    document.readyState = 'interactive';
    dispatch(document, new Event('DOMContentLoaded', { bubbles: true }));
    document.readyState = 'complete';
    dispatch(g, new Event('load'));
  };

  class DOMTokenList {
    constructor(node) { hidden(this, '_node', node); }
    _items() { return (this._node.getAttribute('class') || '').split(/\s+/).filter(Boolean); }
    _write(items) { this._node.setAttribute('class', items.join(' ')); }
    contains(token) { return this._items().includes(String(token)); }
    add(...tokens) { const items = this._items(); for (const token of tokens) if (token && !items.includes(token)) items.push(token); this._write(items); }
    remove(...tokens) { this._write(this._items().filter(item => !tokens.includes(item))); }
    toggle(token, force) { const present = this.contains(token); const add = force === undefined ? !present : !!force; if (add) this.add(token); else this.remove(token); return add; }
    replace(oldToken, newToken) { if (!this.contains(oldToken)) return false; this._write(this._items().map(item => item === oldToken ? newToken : item)); return true; }
    toString() { return this._node.getAttribute('class') || ''; }
    item(index) { return this._items()[index] || null; }
    [Symbol.iterator]() { return this._items()[Symbol.iterator](); }
  }
  prop(DOMTokenList.prototype, 'length', function () { return this._items().length; });
  g.DOMTokenList = DOMTokenList;

  function cssObject(node) {
    const target = {
      setProperty(name, value) { setStyle(node, name, value); },
      removeProperty(name) { const old = this.getPropertyValue(name); setStyle(node, name, null); return old; },
      getPropertyValue(name) { return getStyle(node, name); },
    };
    return new Proxy(target, {
      get(target, key) {
        if (key in target) return target[key];
        if (key === 'cssText') return node.getAttribute('style') || '';
        return typeof key === 'string' ? getStyle(node, key) : undefined;
      },
      set(target, key, value) { if (key === 'cssText') node.setAttribute('style', value); else setStyle(node, key, value); return true; },
    });
  }
  const styleName = name => String(name).replace(/[A-Z]/g, c => '-' + c.toLowerCase());
  function declarations(node) {
    const result = Object.create(null);
    for (const part of (node.getAttribute('style') || '').split(';')) {
      const colon = part.indexOf(':'); if (colon < 0) continue;
      result[part.slice(0, colon).trim().toLowerCase()] = part.slice(colon + 1).trim();
    }
    return result;
  }
  function getStyle(node, name) { return declarations(node)[styleName(name)] || ''; }
  function setStyle(node, name, value) {
    const styles = declarations(node); name = styleName(name);
    if (value === null || value === undefined || value === '') delete styles[name]; else styles[name] = String(value);
    node.setAttribute('style', Object.entries(styles).map(([key, value]) => key + ': ' + value).join('; '));
  }

  class Node extends EventTarget {
    constructor(kind, tag, data, id) {
      super(); hidden(this, '__id', id); hidden(this, '__kind', kind); hidden(this, '__tag', tag);
      hidden(this, '__data', data || ''); hidden(this, '__parent', null); hidden(this, '__children', []);
      hidden(this, '__style', null); hidden(this, '__classList', null);
    }
    get nodeType() { return this.__kind; }
    get nodeName() { return this.__kind === 3 ? '#text' : this.__kind === 8 ? '#comment' : this.__tag.toUpperCase(); }
    get tagName() { return this.__kind === 1 ? this.__tag.toUpperCase() : undefined; }
    get nodeValue() { return this.__kind === 3 || this.__kind === 8 ? this.__data : null; }
    set nodeValue(value) { this.__data = String(value); if (this.__parent) sync(this.__parent); }
    get data() { return this.nodeValue; } set data(value) { this.nodeValue = value; }
    get parentNode() { return this.__parent; }
    get parentElement() { return this.__parent && this.__parent.__kind === 1 ? this.__parent : null; }
    get childNodes() { return this.__children.slice(); }
    get children() { return this.__children.filter(child => child.__kind === 1); }
    get firstChild() { return this.__children[0] || null; }
    get lastChild() { return this.__children[this.__children.length - 1] || null; }
    get firstElementChild() { return this.children[0] || null; }
    get lastElementChild() { const children = this.children; return children[children.length - 1] || null; }
    get nextSibling() { return sibling(this, 1); }
    get previousSibling() { return sibling(this, -1); }
    get nextElementSibling() { let node = this; while ((node = node.nextSibling)) if (node.__kind === 1) return node; return null; }
    get previousElementSibling() { let node = this; while ((node = node.previousSibling)) if (node.__kind === 1) return node; return null; }
    get childElementCount() { return this.children.length; }
    get ownerDocument() { return this === document ? null : document; }
    get isConnected() { for (let node = this; node; node = node.__parent) if (node === document) return true; return false; }
    get textContent() {
      if (this.__kind === 3 || this.__kind === 8) return this.__data;
      return this.__children.map(child => child.__kind === 8 ? '' : child.textContent).join('');
    }
    set textContent(value) {
      if (this.__kind === 3 || this.__kind === 8) { this.nodeValue = value; return; }
      const child = value === '' ? [] : [document.createTextNode(value)];
      setChildren(this, child, true);
    }
    get innerText() { return renderedText(this).replace(/\r\n?/g, '\n').replace(/\n+$/, ''); }
    set innerText(value) {
      const lines = String(value).replace(/\r\n?/g, '\n').split('\n');
      const children = [];
      lines.forEach((line, index) => {
        if (index) children.push(document.createElement('br'));
        if (line) children.push(document.createTextNode(line));
      });
      setChildren(this, children, true);
    }
    get id() { return this.getAttribute('id') || ''; } set id(value) { this.setAttribute('id', value); }
    get className() { return this.getAttribute('class') || ''; } set className(value) { this.setAttribute('class', value); }
    get classList() { return this.__classList || (this.__classList = new DOMTokenList(this)); }
    get style() { return this.__style || (this.__style = cssObject(this)); }
    get dataset() {
      const node = this;
      return new Proxy({}, { get: (_, key) => node.getAttribute('data-' + styleName(key)), set: (_, key, value) => { node.setAttribute('data-' + styleName(key), value); return true; }, deleteProperty: (_, key) => { node.removeAttribute('data-' + styleName(key)); return true; } });
    }
    get value() { return this.__value !== undefined ? this.__value : this.getAttribute('value') || ''; }
    set value(value) { hidden(this, '__value', String(value)); this.setAttribute('value', value); }
    get checked() { return this.__checked !== undefined ? this.__checked : this.hasAttribute('checked'); }
    set checked(value) { hidden(this, '__checked', !!value); if (value) this.setAttribute('checked', ''); else this.removeAttribute('checked'); }
    get disabled() { return this.hasAttribute('disabled'); } set disabled(value) { if (value) this.setAttribute('disabled', ''); else this.removeAttribute('disabled'); }
    get attributes() { return N.attrs(this.__id).map(([name, value]) => ({ name, value })); }
    getAttribute(name) { const value = N.attr(this.__id, String(name).toLowerCase()); return value === null || value === undefined ? null : String(value); }
    hasAttribute(name) { return this.getAttribute(name) !== null; }
    setAttribute(name, value) { N.setAttr(this.__id, String(name), String(value), false); mutated(this, 'attributes', { attributeName: String(name) }); }
    removeAttribute(name) { N.setAttr(this.__id, String(name), '', true); mutated(this, 'attributes', { attributeName: String(name) }); }
    hasAttributes() { return this.attributes.length !== 0; }
    getAttributeNames() { return this.attributes.map(attribute => attribute.name); }
    toggleAttribute(name, force) { const present = this.hasAttribute(name); const add = force === undefined ? !present : !!force; if (add) this.setAttribute(name, ''); else this.removeAttribute(name); return add; }
    get innerHTML() { return this.__children.map(serialize).join(''); }
    set innerHTML(value) {
      const children = parseFragment(String(value)).__children;
      setChildren(this, Array.from(children), true);
    }
    get outerHTML() { return serialize(this); }
    set outerHTML(value) { const parent = this.__parent; if (!parent) return; const children = parseFragment(String(value)).__children; const index = parent.__children.indexOf(this); const next = parent.__children.slice(); next.splice(index, 1, ...children); setChildren(parent, next, true); }
    get childrenCount() { return this.__children.length; }
    appendChild(node) { return insert(this, node, this.__children.length); }
    prepend(...nodes) { insertMany(this, nodes, 0); }
    append(...nodes) { insertMany(this, nodes, this.__children.length); }
    insertBefore(node, reference) { return insert(this, node, reference ? this.__children.indexOf(reference) : this.__children.length); }
    removeChild(node) { const index = this.__children.indexOf(node); if (index < 0) throw new Error('Node is not a child'); const children = this.__children.slice(); children.splice(index, 1); setChildren(this, children, true); return node; }
    replaceChild(node, oldNode) { const index = this.__children.indexOf(oldNode); if (index < 0) throw new Error('Node is not a child'); const children = this.__children.slice(); children.splice(index, 1, node); setChildren(this, children, true); return oldNode; }
    remove() { if (this.__parent) this.__parent.removeChild(this); }
    before(...nodes) { if (this.__parent) insertMany(this.__parent, nodes, this.__parent.__children.indexOf(this)); }
    after(...nodes) { if (this.__parent) insertMany(this.__parent, nodes, this.__parent.__children.indexOf(this) + 1); }
    replaceWith(...nodes) { if (this.__parent) { const parent = this.__parent; const index = parent.__children.indexOf(this); parent.removeChild(this); insertMany(parent, nodes, index); } }
    contains(node) { for (; node; node = node.__parent) if (node === this) return true; return false; }
    getRootNode() { let node = this; while (node.__parent) node = node.__parent; return node; }
    cloneNode(deep) { const clone = this.__kind === 3 ? document.createTextNode(this.__data) : this.__kind === 8 ? document.createComment(this.__data) : document.createElement(this.__tag); for (const [name, value] of N.attrs(this.__id)) clone.setAttribute(name, value); if (deep) for (const child of this.__children) clone.appendChild(child.cloneNode(true)); return clone; }
    matches(selector) { return N.matches(this.__id, selector) || simpleMatch(this, selector); }
    closest(selector) { for (let node = this; node && node.__kind === 1; node = node.__parent) if (node.matches(selector)) return node; return null; }
    querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
    querySelectorAll(selector) { if (this.isConnected) return Array.from(N.select(this.__id, selector, true)); const result = []; const visit = node => { for (const child of node.__children) { if (child.__kind === 1 && child.matches(selector)) result.push(child); visit(child); } }; visit(this); return result; }
    getBoundingClientRect() { const [x, y, width, height] = N.rect(this.__id); return { x, y, width, height, top: y, left: x, right: x + width, bottom: y + height, toJSON() { return this; } }; }
    getClientRects() { const rect = this.getBoundingClientRect(); return rect.width || rect.height ? [rect] : []; }
    focus() { N.focus(this.__id); this.dispatchEvent(new FocusEvent('focus')); }
    blur() { if (N.focused() === this) { N.focus(0); this.dispatchEvent(new FocusEvent('blur')); } }
    click() { this.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true })); }
    dispatchEvent(event) { return dispatch(this, event); }
  }
  g.Node = Node;

  function sibling(node, offset) { if (!node.__parent) return null; const list = node.__parent.__children; return list[list.indexOf(node) + offset] || null; }
  const blockTags = new Set(['p', 'div', 'section', 'article', 'header', 'footer', 'li', 'tr', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6']);
  function renderedText(node) {
    if (node.__kind === 3) return node.__data;
    if (node.__kind === 8) return '';
    if (node.__kind === 1 && node.__tag.toLowerCase() === 'br') return '\n';
    let text = '';
    for (const child of node.__children || []) {
      if (text && !text.endsWith('\n') && child.__kind === 1 && blockTags.has(child.__tag.toLowerCase())) text += '\n';
      text += renderedText(child);
    }
    if (node.__kind === 1 && blockTags.has(node.__tag.toLowerCase()) && text && !text.endsWith('\n')) text += '\n';
    return text;
  }
  function serialize(node) {
    if (node.__kind === 3) return escape(node.__data);
    if (node.__kind === 8) return '<!--' + node.__data + '-->';
    if (node.__kind === 11 || node.__kind === 9) return node.__children.map(serialize).join('');
    const attrs = N.attrs(node.__id).map(([name, value]) => ' ' + name + '="' + quote(value) + '"').join('');
    return '<' + node.__tag + attrs + (voidTags.has(node.__tag.toLowerCase()) ? '>' : '>' + node.__children.map(serialize).join('') + '</' + node.__tag + '>');
  }
  function setChildren(parent, children, native) {
    const expanded = [];
    for (const node of children) {
      if (node.__kind === 11) {
        expanded.push(...node.__children);
        node.__children = [];
      } else expanded.push(node);
    }
    children = expanded;
    for (const child of children) {
      if (child.__parent && child.__parent !== parent) {
        const siblings = child.__parent.__children;
        const index = siblings.indexOf(child);
        if (index >= 0) siblings.splice(index, 1);
      }
    }
    const old = parent.__children || [];
    for (const node of old) if (!children.includes(node) && node.__parent === parent) node.__parent = null;
    parent.__children = children;
    for (const child of children) child.__parent = parent;
    if (native && parent.__kind !== 11) {
      if (parent.isConnected) {
        const result = N.html(parent.__id, children.map(serialize).join(''), children.map(node => node.__id));
        parent.__children = Array.from(result);
        for (const child of parent.__children) {
          child.__parent = parent;
          if (child.__kind === 3 || child.__kind === 8) child.__data = N.text(child.__id);
        }
      }
    }
    mutated(parent, 'childList', { addedNodes: children, removedNodes: old.filter(node => !children.includes(node)) });
    N.dirty();
  }
  function insert(parent, node, index) {
    if (!(node instanceof Node)) node = document.createTextNode(node);
    if (node === parent || node.contains(parent)) throw new Error('HierarchyRequestError');
    const nodes = node.__kind === 11 ? node.__children.slice() : [node];
    const children = parent.__children.filter(child => !nodes.includes(child));
    if (index < 0) index = children.length;
    const before = parent.__children[index];
    const actual = before && !nodes.includes(before) ? children.indexOf(before) : children.length;
    children.splice(actual, 0, ...nodes);
    setChildren(parent, children, true);
    return node;
  }
  function insertMany(parent, nodes, index) { const fragment = document.createDocumentFragment(); for (const node of nodes) fragment.appendChild(node instanceof Node ? node : document.createTextNode(node)); insert(parent, fragment, index); }
  function sync(parent) { if (parent) setChildren(parent, parent.__children.slice(), true); }
  function simpleMatch(node, selector) {
    return String(selector).split(',').some(selector => {
      selector = selector.trim(); if (!selector) return false;
      const id = selector.match(/#([\w-]+)/); if (id && node.id !== id[1]) return false;
      for (const match of selector.matchAll(/\.([\w-]+)/g)) if (!node.classList.contains(match[1])) return false;
      for (const match of selector.matchAll(/\[([\w-]+)(?:=['\"]?([^\]'\"]+)['\"]?)?\]/g)) if (!node.hasAttribute(match[1]) || (match[2] !== undefined && node.getAttribute(match[1]) !== match[2])) return false;
      const tag = selector.match(/^[\w-]+/); return !tag || node.__tag.toLowerCase() === tag[0].toLowerCase();
    });
  }
  function parseFragment(html) {
    const fragment = document.createDocumentFragment(); const stack = [fragment];
    const token = /<!--[\s\S]*?-->|<[^>]*>|[^<]+/g; let match;
    while ((match = token.exec(html))) {
      const text = match[0]; const parent = stack[stack.length - 1];
      if (text.startsWith('<!--')) { parent.appendChild(document.createComment(text.slice(4, -3))); continue; }
      if (text[0] !== '<') { parent.appendChild(document.createTextNode(unescape(text))); continue; }
      if (/^<\//.test(text)) { if (stack.length > 1) stack.pop(); continue; }
      if (/^<!/.test(text)) continue;
      const name = text.match(/^<\s*([\w:-]+)/); if (!name) continue;
      const node = document.createElement(name[1]); const attrs = text.slice(name[0].length, text.length - 1);
      const pattern = /([^\s=\/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+)))?/g; let attr;
      while ((attr = pattern.exec(attrs))) node.setAttribute(attr[1], attr[2] ?? attr[3] ?? attr[4] ?? '');
      parent.appendChild(node);
      if (!voidTags.has(name[1].toLowerCase()) && !/\/>$/.test(text)) stack.push(node);
    }
    return fragment;
  }

  class Element extends Node {}
  class HTMLElement extends Element {}
  class HTMLMediaElement extends HTMLElement {}
  class HTMLAudioElement extends HTMLMediaElement {}
  class HTMLVideoElement extends HTMLMediaElement {}
  class HTMLInputElement extends HTMLElement {}
  class HTMLButtonElement extends HTMLElement {}
  class HTMLCanvasElement extends HTMLElement { getContext() { return null; } }
  Object.assign(g, { Element, HTMLElement, HTMLMediaElement, HTMLAudioElement, HTMLVideoElement, HTMLInputElement, HTMLButtonElement, HTMLCanvasElement });
  // Instances are upgraded to the correct public prototype by the factory.
  g.__neo_make = function (kind, tag, data, id) {
    let object;
    if (kind === 1) {
      const lower = tag.toLowerCase();
      object = lower === 'audio' ? new HTMLAudioElement(kind, tag, data, id) : lower === 'video' ? new HTMLVideoElement(kind, tag, data, id) : lower === 'input' ? new HTMLInputElement(kind, tag, data, id) : lower === 'button' ? new HTMLButtonElement(kind, tag, data, id) : lower === 'canvas' ? new HTMLCanvasElement(kind, tag, data, id) : new HTMLElement(kind, tag, data, id);
    } else object = new Node(kind, tag, data, id);
    return object;
  };
  class NodeList extends Array { item(index) { return this[index] ?? null; } static from(items) { return new NodeList(...items); } }
  class HTMLCollection extends NodeList {}
  g.NodeList = NodeList; g.HTMLCollection = HTMLCollection;

  class Document extends Node {
    constructor() { super(9, '#document', '', 1); this.readyState = 'loading'; this.__root = 0; this.__children = []; }
    get documentElement() { return this.__children[0] || null; }
    get body() { return this.querySelector('body'); }
    get head() { return this.querySelector('head'); }
    get activeElement() { return N.focused(); }
    get title() { const node = this.querySelector('title'); return node ? node.textContent : ''; }
    set title(value) { let node = this.querySelector('title'); if (!node) { node = this.createElement('title'); (this.head || this.documentElement).appendChild(node); } node.textContent = value; N.title(String(value)); }
    get URL() { return location.href; } get documentURI() { return location.href; }
    get cookie() { return ''; } set cookie(_) {}
    createElement(tag) { return N.create(1, String(tag).toLowerCase(), ''); }
    createElementNS(_namespace, tag) { return this.createElement(tag); }
    createTextNode(text) { return N.create(3, '#text', String(text)); }
    createComment(text) { return N.create(8, '#comment', String(text)); }
    createDocumentFragment() { return N.create(11, '#document-fragment', ''); }
    createEvent(type) { return type === 'MouseEvents' ? new MouseEvent('') : new Event(''); }
    getElementById(id) { return this.querySelector('#' + cssEscape(id)); }
    getElementsByClassName(name) { return this.querySelectorAll('.' + cssEscape(name)); }
    getElementsByTagName(name) { return name === '*' ? this.querySelectorAll('*') : this.querySelectorAll(name); }
    getElementsByName(name) { return this.querySelectorAll('[name="' + String(name).replace(/"/g, '\\"') + '"]'); }
    querySelector(selector) { return Array.from(N.select(1, selector, false))[0] || null; }
    querySelectorAll(selector) { return Array.from(N.select(1, selector, true)); }
    elementFromPoint(x, y) { return N.point(Number(x), Number(y)); }
    hasFocus() { return true; }
    adoptNode(node) { node.remove(); return node; }
    importNode(node, deep) { return node.cloneNode(deep); }
  }
  g.Document = Document;
  const document = new Document(); g.document = document;
  g.window = g; g.self = g; g.top = g; g.parent = g; g.frames = g;
  g.globalThis = g;
  g.addEventListener = EventTarget.prototype.addEventListener.bind(g);
  g.removeEventListener = EventTarget.prototype.removeEventListener.bind(g);
  g.dispatchEvent = EventTarget.prototype.dispatchEvent.bind(g);
  hidden(g, '__listeners', Object.create(null));

  const location = {};
  let currentURL = 'about:blank';
  prop(location, 'href', () => currentURL, value => { currentURL = String(value); N.url(currentURL); });
  prop(location, 'protocol', () => { const match = currentURL.match(/^([a-z][\w+.-]*:)/i); return match ? match[1] : ''; });
  prop(location, 'host', () => (currentURL.match(/^[a-z][\w+.-]*:\/\/([^/?#]*)/i) || [])[1] || '');
  prop(location, 'hostname', () => location.host.replace(/:\d+$/, ''));
  prop(location, 'port', () => (location.host.match(/:(\d+)$/) || [])[1] || '');
  prop(location, 'pathname', () => (currentURL.match(/^[a-z][\w+.-]*:\/\/[^/?#]*([^?#]*)/i) || currentURL.match(/^([^?#]*)/) || [])[1] || '/');
  prop(location, 'search', () => { const index = currentURL.indexOf('?'); return index < 0 ? '' : currentURL.slice(index).split('#')[0]; });
  prop(location, 'hash', () => { const index = currentURL.indexOf('#'); return index < 0 ? '' : currentURL.slice(index); });
  location.assign = value => { location.href = value; }; location.replace = value => { location.href = value; }; location.reload = () => N.history(0);
  location.toString = () => currentURL; g.location = location;
  g.__neo_set_url = value => { const old = currentURL; currentURL = String(value); if (old !== currentURL && location.hash) dispatch(g, new Event('hashchange')); };
  const history = { length: 1, state: null,
    pushState(state, _title, url) { this.state = state; if (url !== undefined) { currentURL = String(url); N.setUrl(currentURL); } },
    replaceState(state, _title, url) { this.state = state; if (url !== undefined) { currentURL = String(url); N.setUrl(currentURL); } },
    back() { N.history(-1); }, forward() { N.history(1); }, go(delta) { N.history(Number(delta) || 0); },
  }; g.history = history;
  g.navigator = { userAgent: 'neo-ultralight', appName: 'Netscape', platform: 'Win32', language: 'en-US', languages: ['en-US'], onLine: true, hardwareConcurrency: 1, clipboard: { writeText() { return Promise.resolve(); }, readText() { return Promise.resolve(''); } } };
  g.screen = { width: 1920, height: 1080, availWidth: 1920, availHeight: 1040, colorDepth: 24, pixelDepth: 24 };
  g.innerWidth = 0; g.innerHeight = 0; g.devicePixelRatio = 1;
  const computedStyle = (node, name) => {
    const value = N.style(node.__id, styleName(name));
    // Web CSSOM omits the alpha channel when a hex color is fully opaque.
    return typeof value === 'string' && /^#[\da-f]{8}$/i.test(value) && value.slice(-2).toLowerCase() === 'ff' ? value.slice(0, 7) : value;
  };
  g.getComputedStyle = node => new Proxy({}, { get: (_, key) => key === 'getPropertyValue' ? name => computedStyle(node, name) : computedStyle(node, key) });
  g.requestAnimationFrame = callback => schedule(callback, 0, false, true);
  g.cancelAnimationFrame = id => cancel(id);
  g.setTimeout = (callback, delay, ...args) => schedule(callback, delay, false, false, args);
  g.setInterval = (callback, delay, ...args) => schedule(callback, delay, true, false, args);
  g.clearTimeout = g.clearInterval = cancel;
  const timerFunctions = new Map();
  function schedule(callback, delay, repeat, raf, args = []) {
    if (typeof callback === 'string') callback = new Function(callback);
    if (typeof callback !== 'function') throw new TypeError('callback must be a function');
    const id = N.schedule(Number(delay) || 0, repeat);
    timerFunctions.set(id, { callback, args, raf, repeat });
    return id;
  }
  function cancel(id) { timerFunctions.delete(Number(id)); N.cancel(Number(id)); }
  g.__neo_fire = function (id) { const timer = timerFunctions.get(id); if (!timer) return; if (!timer.repeat) timerFunctions.delete(id); try { timer.callback.apply(g, timer.raf ? [N.now()] : timer.args); } catch (error) { report(error); } };
  g.performance = { now: () => N.now(), timeOrigin: Date.now(), mark() {}, measure() {}, getEntriesByType() { return []; } };
  g.queueMicrotask = g.queueMicrotask || (callback => Promise.resolve().then(callback));
  g.console = { log: (...args) => N.log(2, args.map(display).join(' ')), info: (...args) => N.log(2, args.map(display).join(' ')), debug: (...args) => N.log(3, args.map(display).join(' ')), warn: (...args) => N.log(1, args.map(display).join(' ')), error: (...args) => N.log(0, args.map(display).join(' ')), trace: (...args) => N.log(3, args.map(display).join(' ')) };
  function display(value) { if (typeof value === 'string') return value; try { return JSON.stringify(value); } catch (_) { return String(value); } }
  function report(error) { g.console.error(error && error.stack ? error.stack : String(error)); }
  g.reportError = report;

  class URLSearchParams {
    constructor(init = '') { this._items = []; if (typeof init === 'string') { const text = init.replace(/^\?/, ''); for (const part of text.split('&')) if (part) { const [key, ...rest] = part.split('='); this.append(decode(key), decode(rest.join('='))); } } else if (init instanceof URLSearchParams) this._items = init._items.slice(); else if (init && typeof init === 'object') for (const [key, value] of Object.entries(init)) this.append(key, value); }
    append(key, value) { this._items.push([String(key), String(value)]); }
    set(key, value) { this.delete(key); this.append(key, value); }
    get(key) { const item = this._items.find(item => item[0] === String(key)); return item ? item[1] : null; }
    getAll(key) { return this._items.filter(item => item[0] === String(key)).map(item => item[1]); }
    has(key) { return this._items.some(item => item[0] === String(key)); }
    delete(key) { this._items = this._items.filter(item => item[0] !== String(key)); }
    toString() { return this._items.map(([key, value]) => encode(key) + '=' + encode(value)).join('&'); }
    entries() { return this._items[Symbol.iterator](); } keys() { return this._items.map(item => item[0])[Symbol.iterator](); } values() { return this._items.map(item => item[1])[Symbol.iterator](); }
    [Symbol.iterator]() { return this.entries(); }
  }
  const encode = value => encodeURIComponent(value).replace(/%20/g, '+');
  const decode = value => { try { return decodeURIComponent(String(value).replace(/\+/g, '%20')); } catch (_) { return String(value); } };
  class URL {
    constructor(input, base) { const text = String(input); const origin = base || currentURL; const match = text.match(/^([a-z][\w+.-]*:)?(?:\/\/([^/?#]*))?([^?#]*)(\?[^#]*)?(#.*)?$/i); if (!match) throw new TypeError('Invalid URL'); const baseMatch = String(origin).match(/^([a-z][\w+.-]*:)?(?:\/\/([^/?#]*))?([^?#]*)/i) || []; this.protocol = match[1] || baseMatch[1] || ''; this.host = match[2] || baseMatch[2] || ''; this.pathname = match[3] || (match[2] ? '/' : baseMatch[3] || '/'); if (!match[1] && !match[2] && !text.startsWith('/') && this.pathname) { const dir = (baseMatch[3] || '/').replace(/[^/]*$/, ''); this.pathname = dir + this.pathname; } this.search = match[4] || ''; this.hash = match[5] || ''; this.searchParams = new URLSearchParams(this.search); }
    get href() { return (this.protocol ? this.protocol + (this.host ? '//' + this.host : '') : '') + this.pathname + this.search + this.hash; }
    get origin() { return this.protocol + (this.host ? '//' + this.host : ''); }
    get hostname() { return this.host.replace(/:\d+$/, ''); } get port() { return (this.host.match(/:(\d+)$/) || [])[1] || ''; }
    toString() { return this.href; } toJSON() { return this.href; }
  }
  g.URL = URL; g.URLSearchParams = URLSearchParams;

  class TextEncoder { encode(value) { return new Uint8Array(N.encode(String(value))); } encodeInto(value, dest) { const bytes = this.encode(value); dest.set(bytes.subarray(0, dest.length)); return { read: value.length, written: Math.min(bytes.length, dest.length) }; } }
  class TextDecoder { decode(value) { return N.decode(Array.from(value || [])); } }
  g.TextEncoder = TextEncoder; g.TextDecoder = TextDecoder;
  g.atob = value => String.fromCharCode(...N.atob(String(value)));
  g.btoa = value => N.btoa(Array.from(String(value), char => { if (char.charCodeAt(0) > 255) throw new Error('InvalidCharacterError'); return char.charCodeAt(0); }));
  class Blob { constructor(parts = [], init = {}) { this.type = init.type || ''; this._parts = parts; this.size = parts.reduce((size, part) => size + (part.byteLength || part.length || String(part).length), 0); } arrayBuffer() { return Promise.resolve(new TextEncoder().encode(this._parts.map(String).join('')).buffer); } text() { return Promise.resolve(this._parts.map(String).join('')); } slice(start, end, type) { return new Blob([this._parts.join('').slice(start, end)], { type }); } }
  class File extends Blob { constructor(parts, name, init = {}) { super(parts, init); this.name = name; this.lastModified = init.lastModified || Date.now(); } }
  class FileReader extends EventTarget { readAsText(blob) { blob.text().then(text => { this.result = text; this.dispatchEvent(new Event('load')); }); } readAsArrayBuffer(blob) { blob.arrayBuffer().then(buffer => { this.result = buffer; this.dispatchEvent(new Event('load')); }); } }
  class FormData { constructor() { this._items = []; } append(name, value) { this._items.push([name, value]); } get(name) { const item = this._items.find(item => item[0] === name); return item && item[1]; } getAll(name) { return this._items.filter(item => item[0] === name).map(item => item[1]); } entries() { return this._items[Symbol.iterator](); } [Symbol.iterator]() { return this.entries(); } }
  class DataTransfer { constructor() { this.items = { _files: [], add: file => this.items._files.push(file), length: 0 }; this.files = this.items._files; this.dropEffect = 'none'; this.effectAllowed = 'all'; } setData() {} getData() { return ''; } }
  Object.assign(g, { Blob, File, FileReader, FormData, DataTransfer });

  class AbortSignal extends EventTarget { constructor() { super(); this.aborted = false; this.reason = undefined; } throwIfAborted() { if (this.aborted) throw this.reason; } }
  class AbortController { constructor() { this.signal = new AbortSignal(); } abort(reason) { if (this.signal.aborted) return; this.signal.aborted = true; this.signal.reason = reason || new Error('AbortError'); this.signal.dispatchEvent(new Event('abort')); } }
  g.AbortController = AbortController; g.AbortSignal = AbortSignal;
  const observers = new Set();
  class MutationObserver { constructor(callback) { this.callback = callback; this.targets = []; } observe(target, options) { this.targets.push({ target, options }); observers.add(this); } disconnect() { this.targets = []; observers.delete(this); } takeRecords() { const records = this._records || []; this._records = []; return records; } }
  function mutated(target, type, record) { for (const observer of observers) for (const item of observer.targets) { if (item.target !== target || (type === 'attributes' && !item.options.attributes) || (type === 'childList' && !item.options.childList)) continue; const entry = Object.assign({ type, target }, record); (observer._records || (observer._records = [])).push(entry); if (!observer._queued) { observer._queued = true; queueMicrotask(() => { observer._queued = false; const records = observer.takeRecords(); if (records.length) observer.callback(records, observer); }); } } }
  class ResizeObserver { constructor(callback) { this.callback = callback; } observe(target) { this.target = target; queueMicrotask(() => this.callback([{ target, contentRect: target.getBoundingClientRect() }], this)); } unobserve() {} disconnect() {} }
  class IntersectionObserver { constructor(callback) { this.callback = callback; } observe(target) { queueMicrotask(() => this.callback([{ target, isIntersecting: true, intersectionRatio: 1, boundingClientRect: target.getBoundingClientRect() }], this)); } unobserve() {} disconnect() {} }
  g.MutationObserver = MutationObserver; g.ResizeObserver = ResizeObserver; g.IntersectionObserver = IntersectionObserver;
  g.CSS = { escape: cssEscape, supports() { return true; } };
  g.DOMParser = class { parseFromString(html) { const fragment = parseFragment(html); const doc = new Document(); doc.__children = fragment.__children; for (const child of doc.__children) child.__parent = doc; return doc; } };
  g.__neo_focus_target = function (id) {
    const target = findById(document, id);
    if (!target) return;
    const previous = N.focused();
    if (previous === target) return;
    if (previous) previous.dispatchEvent(new FocusEvent('blur', { relatedTarget: target }));
    N.focus(id);
    target.dispatchEvent(new FocusEvent('focus', { relatedTarget: previous }));
  };
  g.__neo_sync = sync;
})(globalThis);
