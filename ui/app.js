// Kordite - Tauri v2 frontend
// Tauri v2: window.__TAURI__.core.invoke / window.__TAURI__.event.listen

async function getTauri() {
  // wait for Tauri to inject its globals
  for (let i = 0; i < 50; i++) {
    if (window.__TAURI__?.core?.invoke) return window.__TAURI__;
    await new Promise(r => setTimeout(r, 100));
  }
  throw new Error('Tauri not available');
}

let _invoke, _listen, _emit;

async function invoke(cmd, args) {
  return _invoke(cmd, args || {});
}

// ── State ─────────────────────────────────────────────────────
const S = {
  me: null,
  guilds: [],
  dms: [],
  currentGuildId: null,
  channels: [],
  currentChannelId: null,
  messages: {},
};

// ── DOM ───────────────────────────────────────────────────────
const $ = id => document.getElementById(id);

// screens
const loginScreen   = $('login-screen');
const appEl         = $('app');

// login tabs
const tabToken      = $('tab-token');
const tabEmail      = $('tab-email');
const paneToken     = $('pane-token');
const paneEmail     = $('pane-email');
const paneMfa       = $('pane-mfa');

// token login
const tokenInput    = $('token-input');
const loginTokenBtn = $('login-token-btn');
const tokenError    = $('token-error');

// email login
const emailInput    = $('email-input');
const passInput     = $('pass-input');
const loginEmailBtn = $('login-email-btn');
const emailError    = $('email-error');

// mfa
const mfaInput      = $('mfa-input');
const loginMfaBtn   = $('login-mfa-btn');
const mfaError      = $('mfa-error');
let   mfaTicket     = '';

// main UI
const guildList     = $('guild-list');
const homeBtn       = $('home-btn');
const sidebarTitle  = $('sidebar-title');
const channelList   = $('channel-list');
const userAvatar    = $('user-avatar');
const userName      = $('user-name');
const logoutBtn     = $('logout-btn');
const chatPrefix    = $('chat-prefix');
const chatName      = $('chat-name');
const messagesEl    = $('messages');
const messageInput  = $('message-input');

// ── Boot ──────────────────────────────────────────────────────
async function boot() {
  const tauri = await getTauri();
  _invoke = tauri.core.invoke;
  _listen = tauri.event.listen;
  _emit   = tauri.event.emit;

  // gateway events
  await _listen('message_create', e => onNewMessage(e.payload));
  await _listen('message_delete', e => onDeleteMessage(e.payload));

  // check saved token
  try {
    const token = await invoke('check_saved_token');
    if (token) {
      await doLoginWithToken(token, false);
      return;
    }
  } catch(_) {}

  loginScreen.classList.remove('hidden');
}

// ── Login tabs ────────────────────────────────────────────────
tabToken.addEventListener('click', () => {
  tabToken.classList.add('active'); tabEmail.classList.remove('active');
  paneToken.classList.remove('hidden'); paneEmail.classList.add('hidden'); paneMfa.classList.add('hidden');
});
tabEmail.addEventListener('click', () => {
  tabEmail.classList.add('active'); tabToken.classList.remove('active');
  paneEmail.classList.remove('hidden'); paneToken.classList.add('hidden'); paneMfa.classList.add('hidden');
});

// ── Token login ───────────────────────────────────────────────
loginTokenBtn.addEventListener('click', () => {
  const t = tokenInput.value.trim();
  if (!t) return;
  doLoginWithToken(t, true);
});
tokenInput.addEventListener('keydown', e => { if (e.key === 'Enter') loginTokenBtn.click(); });

async function doLoginWithToken(token, saveNew) {
  setBusy(loginTokenBtn, true, 'Connecting…');
  tokenError.classList.add('hidden');
  try {
    const me = await invoke('login', { token });
    S.me = me;
    showApp();
    loadInitialData();
  } catch(err) {
    tokenError.textContent = String(err);
    tokenError.classList.remove('hidden');
    setBusy(loginTokenBtn, false, 'Log In');
  }
}

// ── Email login ───────────────────────────────────────────────
loginEmailBtn.addEventListener('click', doEmailLogin);
passInput.addEventListener('keydown', e => { if (e.key === 'Enter') doEmailLogin(); });

async function doEmailLogin() {
  const email = emailInput.value.trim();
  const pass  = passInput.value;
  if (!email || !pass) return;

  setBusy(loginEmailBtn, true, 'Logging in…');
  emailError.classList.add('hidden');

  try {
    const token = await invoke('login_email', { email, password: pass });
    // got token directly - proceed
    const me = await invoke('login', { token });
    S.me = me;
    showApp();
    loadInitialData();
  } catch(err) {
    const msg = String(err);
    if (msg === 'mfa_required') {
      // need MFA code - server returns ticket in a second call
      // show MFA pane
      try {
        // re-call to get ticket
        const res = await _invoke('login_email_raw', { email, password: pass });
        mfaTicket = res.ticket || '';
      } catch(_) {}
      paneEmail.classList.add('hidden');
      paneMfa.classList.remove('hidden');
      mfaInput.focus();
    } else {
      emailError.textContent = msg;
      emailError.classList.remove('hidden');
    }
    setBusy(loginEmailBtn, false, 'Log In');
  }
}

// ── MFA login ─────────────────────────────────────────────────
loginMfaBtn.addEventListener('click', doMfaLogin);
mfaInput.addEventListener('keydown', e => { if (e.key === 'Enter') doMfaLogin(); });

async function doMfaLogin() {
  const code = mfaInput.value.trim().replace(/\s/g, '');
  if (!code) return;

  setBusy(loginMfaBtn, true, 'Verifying…');
  mfaError.classList.add('hidden');

  try {
    const token = await invoke('login_mfa', { ticket: mfaTicket, code });
    const me = await invoke('login', { token });
    S.me = me;
    showApp();
    loadInitialData();
  } catch(err) {
    mfaError.textContent = String(err);
    mfaError.classList.remove('hidden');
    setBusy(loginMfaBtn, false, 'Verify');
  }
}

function showApp() {
  loginScreen.classList.add('hidden');
  appEl.classList.remove('hidden');
}

function setBusy(btn, busy, label) {
  btn.disabled = busy;
  btn.textContent = label;
}

// ── Main data ─────────────────────────────────────────────────
async function loadInitialData() {
  try {
    S.me = await invoke('get_me');
    renderUserPanel();
  } catch(_) {}

  try {
    S.guilds = await invoke('get_guilds');
    renderGuilds();
  } catch(_) {}

  try {
    S.dms = await invoke('get_dms');
  } catch(_) {}
}

// ── Logout ────────────────────────────────────────────────────
logoutBtn.addEventListener('click', async () => {
  await invoke('logout');
  location.reload();
});

// ── User panel ────────────────────────────────────────────────
function renderUserPanel() {
  if (!S.me) return;
  userName.textContent = S.me.global_name || S.me.username;
  userAvatar.src = avatarUrl(S.me.id, S.me.avatar, 64);
  userAvatar.onerror = () => { userAvatar.src = letterAvatar(userName.textContent); };
}

// ── Guilds ────────────────────────────────────────────────────
function renderGuilds() {
  guildList.innerHTML = '';
  for (const g of S.guilds) {
    const item = document.createElement('div');
    item.className = 'rail-item';
    item.dataset.guildId = g.id;
    item.setAttribute('title', g.name);
    if (S.currentGuildId === g.id) item.classList.add('selected');

    const icon = document.createElement('div');
    icon.className = 'rail-icon';

    if (g.icon) {
      const img = document.createElement('img');
      img.src = `https://cdn.discordapp.com/icons/${g.id}/${g.icon}.png?size=64`;
      img.alt = g.name;
      img.onerror = () => { icon.textContent = abbrev(g.name); img.remove(); };
      icon.appendChild(img);
    } else {
      icon.textContent = abbrev(g.name);
    }

    item.appendChild(icon);
    item.addEventListener('click', () => openGuild(g.id));
    guildList.appendChild(item);
  }
}

function abbrev(name) {
  const words = name.trim().split(/\s+/);
  if (words.length === 1) return words[0].charAt(0).toUpperCase();
  return words.slice(0, 2).map(w => w.charAt(0).toUpperCase()).join('');
}

// ── Home / DMs ────────────────────────────────────────────────
homeBtn.addEventListener('click', openDMs);

async function openDMs() {
  S.currentGuildId = '';
  S.currentChannelId = null;

  if (!S.dms.length) {
    try { S.dms = await invoke('get_dms'); } catch(_) {}
  }
  S.channels = S.dms;

  setRailSelected('');
  sidebarTitle.textContent = 'Direct Messages';
  chatPrefix.textContent = '';
  chatName.textContent = 'Direct Messages';
  messagesEl.innerHTML = emptyState('', 'Direct Messages', 'Pick a conversation from the left');
  messageInput.disabled = true;
  messageInput.placeholder = 'Select a conversation…';
  renderChannels();
}

async function openGuild(guildId) {
  S.currentGuildId = guildId;
  S.currentChannelId = null;

  setRailSelected(guildId);
  const g = S.guilds.find(x => x.id === guildId);
  sidebarTitle.textContent = g?.name || '';
  channelList.innerHTML = '<div class="ch-loading">Loading…</div>';
  chatPrefix.textContent = '#';
  chatName.textContent = 'Select a channel';
  messagesEl.innerHTML = '';
  messageInput.disabled = true;

  try {
    S.channels = await invoke('get_channels', { guildId });
    renderChannels();
  } catch(e) {
    channelList.innerHTML = `<div class="ch-loading">Error: ${e}</div>`;
  }
}

function setRailSelected(guildId) {
  homeBtn.classList.toggle('selected', guildId === '');
  document.querySelectorAll('#guild-list .rail-item').forEach(el => {
    el.classList.toggle('selected', el.dataset.guildId === guildId);
  });
}

// ── Render sidebar channels ───────────────────────────────────
function renderChannels() {
  channelList.innerHTML = '';
  const inDM = S.currentGuildId === '';

  if (inDM) {
    for (const ch of S.channels) {
      const name = dmDisplayName(ch);
      const row  = document.createElement('div');
      row.className = 'dm-row' + (ch.id === S.currentChannelId ? ' selected' : '');

      const av = document.createElement('img');
      av.className = 'dm-avatar';
      av.src = dmAvatarUrl(ch);
      av.onerror = () => { av.src = letterAvatar(name); };

      const nm = document.createElement('div');
      nm.className = 'dm-name';
      nm.textContent = name;

      row.appendChild(av); row.appendChild(nm);
      row.addEventListener('click', () => openChannel(ch.id, name, true));
      channelList.appendChild(row);
    }
    return;
  }

  // guild channels with category headers
  const TEXT_TYPES = new Set([0, 1, 3, 5]);
  for (const ch of S.channels) {
    if (ch.type === 4) {
      const cat = document.createElement('div');
      cat.className = 'channel-category';
      cat.textContent = ch.name || '';
      channelList.appendChild(cat);
      continue;
    }
    if (!TEXT_TYPES.has(ch.type)) continue;

    const row  = document.createElement('div');
    row.className = 'channel-row' + (ch.id === S.currentChannelId ? ' selected' : '');

    const icon = document.createElement('span');
    icon.className = 'ch-icon';
    icon.textContent = ch.type === 5 ? '📢' : '#';

    const nm = document.createElement('span');
    nm.className = 'ch-name';
    nm.textContent = ch.name || 'unknown';

    row.appendChild(icon); row.appendChild(nm);
    row.addEventListener('click', () => openChannel(ch.id, ch.name || '', false));
    channelList.appendChild(row);
  }
}

// ── Open channel ──────────────────────────────────────────────
async function openChannel(channelId, name, isDM) {
  S.currentChannelId = channelId;
  chatPrefix.textContent = isDM ? '@' : '#';
  chatName.textContent = name;
  messageInput.placeholder = `Message ${isDM ? '@' : '#'}${name}`;
  messageInput.disabled = false;

  renderChannels(); // refresh selected state

  if (S.messages[channelId]) {
    renderMessages(channelId);
    return;
  }

  messagesEl.innerHTML = '<div class="msg-loading">Loading…</div>';
  try {
    const msgs = await invoke('get_messages', { channelId });
    S.messages[channelId] = msgs;
    renderMessages(channelId);
  } catch(e) {
    messagesEl.innerHTML = `<div class="msg-loading">Failed: ${e}</div>`;
  }
}

// ── Render messages ───────────────────────────────────────────
function renderMessages(channelId) {
  const msgs = S.messages[channelId] || [];
  messagesEl.innerHTML = '';

  if (!msgs.length) {
    messagesEl.innerHTML = emptyState(
      chatPrefix.textContent, chatName.textContent,
      'Be the first to send a message!'
    );
    return;
  }

  let lastAuthorId = null, lastTs = null;
  for (const msg of msgs) {
    messagesEl.appendChild(buildMessageEl(msg, lastAuthorId, lastTs));
    lastAuthorId = msg.author.id;
    lastTs = new Date(msg.timestamp);
  }
  scrollToBottom();
}

function buildMessageEl(msg, lastAuthorId, lastTs) {
  const myId   = S.me?.id;
  const isMention = msg.mention_everyone || (msg.mentions || []).some(u => u.id === myId);
  const ts     = new Date(msg.timestamp);
  const diff   = lastTs ? (ts - lastTs) / 60000 : 999;
  const grouped = msg.author.id === lastAuthorId && diff < 5;

  const displayName = msg.member?.nick || msg.author.global_name || msg.author.username;
  const avSrc = avatarUrl(msg.author.id, msg.author.avatar, 40);

  // build attachments HTML - show images inline, files as links
  const IMAGE_EXT = /\.(png|jpg|jpeg|gif|webp|svg)(\?|$)/i;
  const IMAGE_CT  = /^image\//i;
  const attachHtml = (msg.attachments || []).map(a => {
    const isImg = IMAGE_CT.test(a.content_type || '') || IMAGE_EXT.test(a.url);
    if (isImg) {
      const w = a.width  ? Math.min(a.width,  400) : 300;
      const h = a.height ? Math.min(a.height, 300) : 200;
      return `<div class="msg-img-wrap">
        <img class="msg-img" src="${a.url}" alt="${esc(a.filename)}"
             style="max-width:${w}px;max-height:${h}px"
             onerror="this.closest('.msg-img-wrap').innerHTML='<div class=msg-attachment>📎 <a href=\\'${a.url}\\' target=\\'_blank\\'>${esc(a.filename)}</a></div>'"
             loading="lazy">
      </div>`;
    }
    return `<div class="msg-attachment">📎 <a href="${a.url}" target="_blank">${esc(a.filename)}</a></div>`;
  }).join('');

  const el = document.createElement('div');
  el.className = 'message' + (isMention ? ' mention' : '') + (grouped ? ' grouped' : '');
  el.dataset.msgId = msg.id;

  el.innerHTML = `
    <img class="msg-avatar" src="${avSrc}" alt=""
         onerror="this.src='${letterAvatar(displayName)}'">
    <div class="msg-body">
      <div class="msg-header">
        <span class="msg-author">${esc(displayName)}</span>
        <span class="msg-time">${fmtTime(ts)}</span>
      </div>
      ${msg.content ? `<div class="msg-content">${fmtContent(msg.content)}</div>` : ''}
      ${attachHtml}
    </div>`;
  return el;
}

// ── Gateway events ────────────────────────────────────────────
function onNewMessage(msg) {
  const ch = msg.channel_id;
  if (!S.messages[ch]) S.messages[ch] = [];
  if (S.messages[ch].some(m => m.id === msg.id)) return;
  S.messages[ch].push(msg);
  if (ch !== S.currentChannelId) return;

  const msgs = S.messages[ch];
  const prev = msgs[msgs.length - 2] || null;
  const prevTs = prev ? new Date(prev.timestamp) : null;
  const empty = messagesEl.querySelector('.empty-state');
  if (empty) empty.remove();
  messagesEl.appendChild(buildMessageEl(msg,
    prev?.author?.id || null, prevTs));
  scrollToBottom();
}

function onDeleteMessage({ id, channel_id }) {
  if (S.messages[channel_id]) {
    S.messages[channel_id] = S.messages[channel_id].filter(m => m.id !== id);
  }
  messagesEl.querySelector(`[data-msg-id="${id}"]`)?.remove();
}

// ── Send ──────────────────────────────────────────────────────
messageInput.addEventListener('keydown', async e => {
  if (e.key !== 'Enter' || e.shiftKey || !S.currentChannelId) return;
  const content = messageInput.value.trim();
  if (!content) return;
  messageInput.value = '';
  try {
    await invoke('send_message', { channelId: S.currentChannelId, content });
  } catch(err) { console.error('send:', err); }
});

// ── Helpers ───────────────────────────────────────────────────
function avatarUrl(userId, hash, size) {
  if (hash) return `https://cdn.discordapp.com/avatars/${userId}/${hash}.png?size=${size}`;
  const idx = Number(BigInt(userId || '0') % 6n);
  return `https://cdn.discordapp.com/embed/avatars/${idx}.png`;
}

function dmDisplayName(ch) {
  if (ch.type === 1) {
    const r = (ch.recipients || [])[0];
    if (r) return r.global_name || r.username;
  }
  if (ch.type === 3) {
    if (ch.name) return ch.name;
    return (ch.recipients || []).map(r => r.global_name || r.username).join(', ') || 'Group DM';
  }
  return ch.name || 'Direct Message';
}

function dmAvatarUrl(ch) {
  if (ch.type === 1) {
    const r = (ch.recipients || [])[0];
    if (r) return avatarUrl(r.id, r.avatar, 32);
  }
  if (ch.type === 3 && ch.icon) {
    return `https://cdn.discordapp.com/channel-icons/${ch.id}/${ch.icon}.png?size=32`;
  }
  return letterAvatar(dmDisplayName(ch));
}

function letterAvatar(name) {
  const letter = (name || '?').charAt(0).toUpperCase();
  const palette = ['#1a72e8','#2fb87a','#ef5561','#e8a33d','#54abff','#eb459e','#9c59d1'];
  const color = palette[letter.charCodeAt(0) % palette.length];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40">
    <circle cx="20" cy="20" r="20" fill="${color}"/>
    <text x="20" y="27" text-anchor="middle" font-size="18"
          font-family="system-ui,sans-serif" font-weight="bold" fill="white">${letter}</text></svg>`;
  return 'data:image/svg+xml;base64,' + btoa(unescape(encodeURIComponent(svg)));
}

function esc(s) {
  return String(s)
    .replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
}

function fmtTime(d) {
  return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

function fmtContent(text) {
  if (!text) return '';
  let s = esc(text);
  s = s.replace(/(https?:\/\/[^\s<>"]+)/g, '<a href="$1" target="_blank">$1</a>');
  s = s.replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>');
  s = s.replace(/\*(.+?)\*/g, '<em>$1</em>');
  s = s.replace(/`([^`\n]+)`/g, '<code style="background:rgba(255,255,255,.1);padding:1px 4px;border-radius:3px">$1</code>');
  s = s.replace(/&lt;@!?(\d+)&gt;/g,
    '<span style="color:var(--accent);background:rgba(26,114,232,.2);padding:0 2px;border-radius:3px;cursor:default">@user</span>');
  s = s.replace(/\n/g, '<br>');
  return s;
}
  return `<div class="empty-state">
    <div style="font-size:48px">${prefix === '@' ? '💬' : '#'}</div>
    <h2>${esc(prefix)}${esc(name)}</h2>
    <p>${esc(sub)}</p>
  </div>`;
}

function scrollToBottom() {
  messagesEl.scrollTop = messagesEl.scrollHeight;
}

// ── Start ─────────────────────────────────────────────────────
boot().catch(err => {
  document.body.innerHTML = `<div style="color:red;padding:20px">Boot error: ${err}</div>`;
});
