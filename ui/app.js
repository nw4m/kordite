// Kordite - full featured Discord client UI

async function invoke(cmd, args) {
  return window.__TAURI__.core.invoke(cmd, args || {});
}

// ── State ─────────────────────────────────────────────────────
const S = {
  me: null, guilds: [], dms: [],
  currentGuildId: null, channels: [], currentChannelId: null,
  messages: {},
  guildEmojis: {},   // guildId -> [{id,name,animated}]
  members: [],       // current guild members cache
};

// ── DOM ───────────────────────────────────────────────────────
const $ = id => document.getElementById(id);
const loginScreen = $('login-screen'), appEl = $('app');
const tabToken = $('tab-token'), tabEmail = $('tab-email');
const paneToken = $('pane-token'), paneEmail = $('pane-email'), paneMfa = $('pane-mfa');
const tokenInput = $('token-input'), loginTokenBtn = $('login-token-btn'), tokenError = $('token-error');
const emailInput = $('email-input'), passInput = $('pass-input'), loginEmailBtn = $('login-email-btn'), emailError = $('email-error');
const mfaInput = $('mfa-input'), loginMfaBtn = $('login-mfa-btn'), mfaError = $('mfa-error');
let mfaTicket = '';
const guildList = $('guild-list'), homeBtn = $('home-btn');
const sidebarTitle = $('sidebar-title'), channelList = $('channel-list');
const userAvatar = $('user-avatar'), userName = $('user-name'), logoutBtn = $('logout-btn');
const chatPrefix = $('chat-prefix'), chatName = $('chat-name');
const messagesEl = $('messages'), messageInput = $('message-input');

// ── Boot ──────────────────────────────────────────────────────
async function boot() {
  window.__TAURI__.event.listen('message_create', e => onNewMessage(e.payload));
  window.__TAURI__.event.listen('message_delete', e => onDeleteMessage(e.payload));
  try {
    const token = await invoke('check_saved_token');
    if (token) { await doLoginWithToken(token); return; }
  } catch(_) {}
  loginScreen.classList.remove('hidden');
}

// ── Login ─────────────────────────────────────────────────────
tabToken.addEventListener('click', () => {
  tabToken.classList.add('active'); tabEmail.classList.remove('active');
  paneToken.classList.remove('hidden'); paneEmail.classList.add('hidden'); paneMfa.classList.add('hidden');
});
tabEmail.addEventListener('click', () => {
  tabEmail.classList.add('active'); tabToken.classList.remove('active');
  paneEmail.classList.remove('hidden'); paneToken.classList.add('hidden'); paneMfa.classList.add('hidden');
});
loginTokenBtn.addEventListener('click', () => { const t = tokenInput.value.trim(); if (t) doLoginWithToken(t); });
tokenInput.addEventListener('keydown', e => { if (e.key === 'Enter') loginTokenBtn.click(); });

async function doLoginWithToken(token) {
  setBusy(loginTokenBtn, true, 'Connecting…');
  tokenError.classList.add('hidden');
  try {
    S.me = await invoke('login', { token });
    showApp(); loadInitialData();
  } catch(err) {
    tokenError.textContent = String(err);
    tokenError.classList.remove('hidden');
    setBusy(loginTokenBtn, false, 'Log In');
  }
}

loginEmailBtn.addEventListener('click', doEmailLogin);
passInput.addEventListener('keydown', e => { if (e.key === 'Enter') doEmailLogin(); });
async function doEmailLogin() {
  const email = emailInput.value.trim(), pass = passInput.value;
  if (!email || !pass) return;
  setBusy(loginEmailBtn, true, 'Logging in…');
  emailError.classList.add('hidden');
  try {
    const token = await invoke('login_email', { email, password: pass });
    S.me = await invoke('login', { token });
    showApp(); loadInitialData();
  } catch(err) {
    const msg = String(err);
    if (msg.startsWith('mfa_required:')) {
      // ticket is embedded in the error: "mfa_required:<ticket>"
      mfaTicket = msg.slice('mfa_required:'.length);
      paneEmail.classList.add('hidden');
      paneMfa.classList.remove('hidden');
      mfaInput.focus();
    } else if (msg === 'mfa_required') {
      // fallback: try to get ticket via raw call
      try {
        const r = await invoke('login_email_raw', { email, password: pass });
        mfaTicket = r.ticket || '';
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
loginMfaBtn.addEventListener('click', doMfaLogin);
mfaInput.addEventListener('keydown', e => { if (e.key === 'Enter') doMfaLogin(); });
async function doMfaLogin() {
  const code = mfaInput.value.trim().replace(/\s/g, '');
  if (!code) return;
  setBusy(loginMfaBtn, true, 'Verifying…');
  mfaError.classList.add('hidden');
  try {
    const token = await invoke('login_mfa', { ticket: mfaTicket, code });
    S.me = await invoke('login', { token });
    showApp(); loadInitialData();
  } catch(err) { mfaError.textContent = String(err); mfaError.classList.remove('hidden'); setBusy(loginMfaBtn, false, 'Verify'); }
}

function showApp() { loginScreen.classList.add('hidden'); appEl.classList.remove('hidden'); }
function setBusy(btn, busy, label) { btn.disabled = busy; btn.textContent = label; }

async function loadInitialData() {
  try { S.me = await invoke('get_me'); renderUserPanel(); } catch(_) {}
  try { S.guilds = await invoke('get_guilds'); renderGuilds(); } catch(_) {}
  try { S.dms = await invoke('get_dms'); } catch(_) {}
}

logoutBtn.addEventListener('click', async () => { await invoke('logout'); location.reload(); });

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
    item.className = 'rail-item' + (S.currentGuildId === g.id ? ' selected' : '');
    item.dataset.guildId = g.id;
    item.setAttribute('title', g.name);
    const icon = document.createElement('div');
    icon.className = 'rail-icon';
    if (g.icon) {
      const img = document.createElement('img');
      img.src = `https://cdn.discordapp.com/icons/${g.id}/${g.icon}.png?size=64`;
      img.onerror = () => { icon.textContent = abbrev(g.name); img.remove(); };
      icon.appendChild(img);
    } else { icon.textContent = abbrev(g.name); }
    item.appendChild(icon);
    item.addEventListener('click', () => openGuild(g.id));
    guildList.appendChild(item);
  }
}
function abbrev(name) {
  const w = name.trim().split(/\s+/);
  return w.length === 1 ? w[0][0].toUpperCase() : w.slice(0,2).map(x=>x[0].toUpperCase()).join('');
}

homeBtn.addEventListener('click', openDMs);
async function openDMs() {
  S.currentGuildId = ''; S.currentChannelId = null;
  if (!S.dms.length) try { S.dms = await invoke('get_dms'); } catch(_) {}
  S.channels = S.dms; S.members = [];
  setRailSelected(''); sidebarTitle.textContent = 'Direct Messages';
  chatPrefix.textContent = ''; chatName.textContent = 'Direct Messages';
  messagesEl.innerHTML = emptyState('', 'Direct Messages', 'Pick a conversation');
  messageInput.disabled = true; renderChannels();
}

async function openGuild(guildId) {
  S.currentGuildId = guildId; S.currentChannelId = null;
  setRailSelected(guildId);
  const g = S.guilds.find(x => x.id === guildId);
  sidebarTitle.textContent = g?.name || '';
  channelList.innerHTML = '<div class="ch-loading">Loading…</div>';
  chatPrefix.textContent = '#'; chatName.textContent = 'Select a channel';
  messagesEl.innerHTML = ''; messageInput.disabled = true;
  try {
    S.channels = await invoke('get_channels', { guildId }); renderChannels();
    // load emojis in background
    if (!S.guildEmojis[guildId]) {
      invoke('get_emojis', { guildId }).then(emojis => { S.guildEmojis[guildId] = emojis; }).catch(()=>{});
    }
    // cache members
    invoke('get_members', { guildId, query: '', limit: 100 }).then(m => { S.members = m || []; }).catch(()=>{});
  } catch(e) { channelList.innerHTML = `<div class="ch-loading">Error: ${e}</div>`; }
}

function setRailSelected(guildId) {
  homeBtn.classList.toggle('selected', guildId === '');
  document.querySelectorAll('#guild-list .rail-item').forEach(el => {
    el.classList.toggle('selected', el.dataset.guildId === guildId);
  });
}

// ── Channels sidebar ──────────────────────────────────────────
function renderChannels() {
  channelList.innerHTML = '';
  const inDM = S.currentGuildId === '';
  if (inDM) {
    for (const ch of S.channels) {
      const name = dmDisplayName(ch);
      const row = document.createElement('div');
      row.className = 'dm-row' + (ch.id === S.currentChannelId ? ' selected' : '');
      const av = document.createElement('img');
      av.className = 'dm-avatar'; av.src = dmAvatarUrl(ch);
      av.onerror = () => { av.src = letterAvatar(name); };
      const nm = document.createElement('div');
      nm.className = 'dm-name'; nm.textContent = name;
      row.appendChild(av); row.appendChild(nm);
      row.addEventListener('click', () => openChannel(ch.id, name, true));
      channelList.appendChild(row);
    }
    return;
  }
  for (const ch of S.channels) {
    if (ch.type === 4) {
      const cat = document.createElement('div');
      cat.className = 'channel-category'; cat.textContent = ch.name || '';
      channelList.appendChild(cat); continue;
    }
    if (![0,1,3,5].includes(ch.type)) continue;
    const row = document.createElement('div');
    row.className = 'channel-row' + (ch.id === S.currentChannelId ? ' selected' : '');
    row.innerHTML = `<span class="ch-icon">${ch.type===5?'📢':'#'}</span><span class="ch-name">${esc(ch.name||'')}</span>`;
    row.addEventListener('click', () => openChannel(ch.id, ch.name||'', false));
    channelList.appendChild(row);
  }
}

async function openChannel(channelId, name, isDM) {
  S.currentChannelId = channelId;
  chatPrefix.textContent = isDM ? '@' : '#';
  chatName.textContent = name;
  messageInput.dataset.placeholder = `Message ${isDM?'@':'#'}${name}`;
  messageInput.placeholder = `Message ${isDM?'@':'#'}${name}`;
  messageInput.disabled = false;
  renderChannels();
  if (S.messages[channelId]) { renderMessages(channelId); return; }
  messagesEl.innerHTML = '<div class="msg-loading">Loading…</div>';
  try {
    const msgs = await invoke('get_messages', { channelId });
    S.messages[channelId] = msgs; renderMessages(channelId);
  } catch(e) {
    const err = String(e).toLowerCase();
    const noAccess = err.includes('no permission') || err.includes('missing access')
                  || err.includes('403') || err.includes('forbidden');
    if (noAccess) {
      messageInput.disabled = true;
      messageInput.placeholder = 'You don\'t have permission to view this channel';
      messagesEl.innerHTML = `<div class="no-permission">
        <svg width="48" height="48" viewBox="0 0 24 24" fill="currentColor" style="opacity:.3">
          <path d="M18 8h-1V6c0-2.76-2.24-5-5-5S7 3.24 7 6v2H6c-1.1 0-2 .9-2 2v10c0 1.1.9 2 2 2h12c1.1 0 2-.9 2-2V10c0-1.1-.9-2-2-2zm-6 9c-1.1 0-2-.9-2-2s.9-2 2-2 2 .9 2 2-.9 2-2 2zm3.1-9H8.9V6c0-1.71 1.39-3.1 3.1-3.1 1.71 0 3.1 1.39 3.1 3.1v2z"/>
        </svg>
        <p>You don't have permission to view this channel</p>
      </div>`;
    } else {
      messagesEl.innerHTML = `<div class="msg-loading">Failed to load: ${esc(String(e))}</div>`;
    }
  }
}

// ── Render messages ───────────────────────────────────────────
function renderMessages(channelId) {
  const msgs = S.messages[channelId] || [];
  messagesEl.innerHTML = '';
  if (!msgs.length) {
    messagesEl.innerHTML = emptyState(chatPrefix.textContent, chatName.textContent, 'Be the first to send a message!');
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
  const myId = S.me?.id;
  const isMention = msg.mention_everyone || (msg.mentions||[]).some(u => u.id === myId);
  const ts = new Date(msg.timestamp);
  const diff = lastTs ? (ts - lastTs) / 60000 : 999;
  const grouped = msg.author.id === lastAuthorId && diff < 5;
  const displayName = msg.member?.nick || msg.author.global_name || msg.author.username;
  const avSrc = avatarUrl(msg.author.id, msg.author.avatar, 40);

  const el = document.createElement('div');
  el.className = 'message' + (isMention?' mention':'') + (grouped?' grouped':'');
  el.dataset.msgId = msg.id;

  // reply reference
  let replyHtml = '';
  if (msg.referenced_message) {
    const r = msg.referenced_message;
    const rName = r.member?.nick || r.author?.global_name || r.author?.username || 'Unknown';
    replyHtml = `<div class="reply-ref">
      <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor" style="opacity:.6"><path d="M20 11H7.83l5.59-5.59L12 4l-8 8 8 8 1.41-1.41L7.83 13H20v-2z"/></svg>
      <img class="reply-avatar" src="${avatarUrl(r.author?.id,'',16)}" onerror="this.style.display='none'">
      <span class="reply-author">${esc(rName)}</span>
      <span class="reply-content">${esc((r.content||'').slice(0,80))}</span>
    </div>`;
  }

  // attachments
  const IMAGE_EXT = /\.(png|jpg|jpeg|gif|webp)(\?|$)/i;
  const IMAGE_CT = /^image\//i;
  const attachHtml = (msg.attachments||[]).map(a => {
    const isImg = IMAGE_CT.test(a.content_type||'') || IMAGE_EXT.test(a.url);
    if (isImg) {
      const w = a.width ? Math.min(a.width, 400) : 300;
      const h = a.height ? Math.min(a.height, 300) : 200;
      return `<div class="msg-img-wrap"><img class="msg-img" src="${a.url}" alt="${esc(a.filename)}" style="max-width:${w}px;max-height:${h}px" loading="lazy"></div>`;
    }
    return `<div class="msg-attachment">📎 <a href="${a.url}" target="_blank">${esc(a.filename)}</a></div>`;
  }).join('');

  // embeds
  const embedsHtml = (msg.embeds||[]).map(renderEmbed).join('');

  // components v1 + v2
  const compsHtml = (msg.components||[]).map(renderComponent).join('');

  // reactions
  const reactHtml = (msg.reactions||[]).length
    ? `<div class="reactions">${(msg.reactions||[]).map(r => renderReaction(r, msg.id)).join('')}</div>`
    : '';

  // stickers
  const stickersHtml = (msg.sticker_items||[]).map(st =>
    `<img class="msg-sticker" src="https://media.discordapp.net/stickers/${st.id}.png?size=160" title="${esc(st.name||'')}">`,
  ).join('');

  el.innerHTML = `${replyHtml}
    <img class="msg-avatar" src="${avSrc}" alt="" onerror="this.src='${letterAvatar(displayName)}'">
    <div class="msg-body">
      <div class="msg-header">
        <span class="msg-author">${esc(displayName)}</span>
        <span class="msg-time">${fmtTime(ts)}</span>
        ${msg.edited_timestamp ? '<span class="msg-edited">(edited)</span>' : ''}
      </div>
      ${msg.content ? `<div class="msg-content">${fmtContent(msg.content)}</div>` : ''}
      ${attachHtml}${stickersHtml}${embedsHtml}${compsHtml}${reactHtml}
    </div>`;

  // reaction click handler
  el.querySelectorAll('.reaction').forEach(btn => {
    btn.addEventListener('click', async () => {
      const emojiStr = btn.dataset.emoji;
      const msgId = msg.id;
      const ch = msg.channel_id;
      try {
        if (btn.classList.contains('reacted')) {
          await invoke('remove_reaction', { channelId: ch, messageId: msgId, emoji: emojiStr });
        } else {
          await invoke('add_reaction', { channelId: ch, messageId: msgId, emoji: emojiStr });
        }
      } catch(e) { console.error('reaction:', e); }
    });
  });

  return el;
}

// ── Embed renderer ────────────────────────────────────────────
function renderEmbed(e) {
  if (!e) return '';
  const color = e.color ? `border-left:3px solid #${e.color.toString(16).padStart(6,'0')}` : 'border-left:3px solid var(--border)';
  let html = `<div class="embed" style="${color}">`;
  if (e.author) html += `<div class="embed-author">${e.author.icon_url?`<img src="${e.author.icon_url}" class="embed-author-icon">`:''}<span>${esc(e.author.name||'')}</span></div>`;
  if (e.title) html += `<div class="embed-title">${e.url?`<a href="${e.url}" target="_blank">${esc(e.title)}</a>`:esc(e.title)}</div>`;
  if (e.description) html += `<div class="embed-desc">${fmtContent(e.description)}</div>`;
  if (e.fields && e.fields.length) {
    html += '<div class="embed-fields">';
    for (const f of e.fields) {
      html += `<div class="embed-field${f.inline?' inline':''}"><div class="embed-field-name">${esc(f.name||'')}</div><div class="embed-field-value">${fmtContent(f.value||'')}</div></div>`;
    }
    html += '</div>';
  }
  if (e.image) html += `<img class="embed-image" src="${e.image.url}" loading="lazy">`;
  if (e.thumbnail) html += `<img class="embed-thumb" src="${e.thumbnail.url}" loading="lazy">`;
  if (e.footer) html += `<div class="embed-footer">${e.footer.icon_url?`<img src="${e.footer.icon_url}" class="embed-footer-icon">`:''}<span>${esc(e.footer.text||'')}</span></div>`;
  html += '</div>';
  return html;
}

// ── Component renderer (v1 + v2) ──────────────────────────────
function renderComponent(comp) {
  if (!comp) return '';
  // type 1 = action row
  if (comp.type === 1) {
    const inner = (comp.components||[]).map(renderComponent).join('');
    return `<div class="comp-row">${inner}</div>`;
  }
  // type 2 = button
  if (comp.type === 2) {
    const styles = ['','btn-primary','btn-secondary','btn-success','btn-danger','btn-link'];
    const cls = styles[comp.style||1] || 'btn-secondary';
    const disabled = comp.disabled ? ' disabled' : '';
    const emoji = comp.emoji ? renderComponentEmoji(comp.emoji) : '';
    const url = comp.url ? `href="${comp.url}" target="_blank"` : '';
    const tag = comp.url ? 'a' : 'button';
    return `<${tag} class="comp-btn ${cls}"${disabled} ${url}>${emoji}${esc(comp.label||'')}</${tag}>`;
  }
  // type 3 = select menu
  if (comp.type === 3) {
    return `<div class="comp-select"><select disabled><option>${esc(comp.placeholder||'Select…')}</option></select></div>`;
  }
  // type 9 = text display (components v2)
  if (comp.type === 9) return `<div class="comp-text">${fmtContent(comp.content||'')}</div>`;
  // type 10 = thumbnail (components v2)
  if (comp.type === 10) return `<img class="comp-thumbnail" src="${comp.media?.url||''}" loading="lazy">`;
  // type 11 = media gallery (components v2)
  if (comp.type === 11) {
    const imgs = (comp.items||[]).map(i => `<img class="comp-gallery-img" src="${i.media?.url||''}" loading="lazy">`).join('');
    return `<div class="comp-gallery">${imgs}</div>`;
  }
  // type 12 = file component (components v2)
  if (comp.type === 12) return `<div class="msg-attachment">📎 <a href="${comp.file?.url||''}" target="_blank">${esc(comp.file?.filename||'File')}</a></div>`;
  // type 14 = separator
  if (comp.type === 14) return '<hr class="comp-sep">';
  // type 17 = container (v2)
  if (comp.type === 17) {
    const inner = (comp.components||[]).map(renderComponent).join('');
    const color = comp.accent_color ? `border-left:3px solid #${comp.accent_color.toString(16).padStart(6,'0')}` : '';
    return `<div class="comp-container" style="${color}">${inner}</div>`;
  }
  return '';
}

function renderComponentEmoji(emoji) {
  if (!emoji) return '';
  if (emoji.id) {
    const ext = emoji.animated ? 'gif' : 'png';
    return `<img src="https://cdn.discordapp.com/emojis/${emoji.id}.${ext}?size=16" class="btn-emoji">`;
  }
  return `<span>${emoji.name||''}</span>`;
}

// ── Reaction renderer ─────────────────────────────────────────
function renderReaction(r, msgId) {
  const emoji = r.emoji;
  let display = '';
  if (emoji.id) {
    const ext = emoji.animated ? 'gif' : 'png';
    display = `<img src="https://cdn.discordapp.com/emojis/${emoji.id}.${ext}?size=16" class="reaction-emoji">`;
  } else {
    display = `<span>${emoji.name||''}</span>`;
  }
  const emojiStr = emoji.id ? `${emoji.name}:${emoji.id}` : (emoji.name||'');
  return `<button class="reaction${r.me?' reacted':''}" data-emoji="${esc(emojiStr)}" title="${esc(emojiStr)}">
    ${display}<span class="reaction-count">${r.count}</span>
  </button>`;
}

// ── Context menu + edit/delete/reply/react ────────────────────
const ctxMenu     = $('ctx-menu');
const ctxReply    = $('ctx-reply');
const ctxReact    = $('ctx-react');
const ctxEdit     = $('ctx-edit');
const ctxDelete   = $('ctx-delete');
const ctxDividerDel = $('ctx-divider-del');
const quickReact  = $('quick-react');
const editBar     = $('edit-bar');
const editCancel  = $('edit-cancel');
const replyBar    = $('reply-bar');
const replyCancel = $('reply-cancel');
const replyToName = $('reply-to-name');

// state for context operations
let ctxMsg = null;      // current message in context menu
let editingMsgId = null;
let replyingTo = null;  // { id, authorName }

const QUICK_EMOJIS = ['👍','❤️','😂','😮','😢','🔥','✨','💯'];

// close context menu on outside click
document.addEventListener('click', e => {
  if (!ctxMenu?.contains(e.target)) ctxMenu?.classList.add('hidden');
  if (!quickReact?.contains(e.target)) quickReact?.classList.add('hidden');
  if (!emojiPicker?.contains(e.target) && e.target !== emojiBtn) emojiPicker?.classList.add('hidden');
});

// right-click on message
messagesEl.addEventListener('contextmenu', e => {
  const msgEl = e.target.closest('.message');
  if (!msgEl) return;
  e.preventDefault();

  const msgId = msgEl.dataset.msgId;
  const ch = S.currentChannelId;
  const msgs = S.messages[ch] || [];
  ctxMsg = msgs.find(m => m.id === msgId);
  if (!ctxMsg) return;

  const isOwn = ctxMsg.author.id === S.me?.id;

  // show/hide edit+delete for own messages
  ctxEdit.style.display = isOwn ? '' : 'none';
  ctxDelete.style.display = isOwn ? '' : 'none';
  ctxDividerDel.style.display = isOwn ? '' : 'none';

  // position menu near cursor
  positionPopup(ctxMenu, e.clientX, e.clientY);
  ctxMenu.classList.remove('hidden');
});

function positionPopup(el, x, y) {
  el.style.left = x + 'px';
  el.style.top  = y + 'px';
  el.classList.remove('hidden');
  // keep inside viewport
  const r = el.getBoundingClientRect();
  if (r.right  > window.innerWidth)  el.style.left = (x - r.width)  + 'px';
  if (r.bottom > window.innerHeight) el.style.top  = (y - r.height) + 'px';
}

// ── Reply ─────────────────────────────────────────────────────
ctxReply?.addEventListener('click', () => {
  if (!ctxMsg) return;
  ctxMenu.classList.add('hidden');
  replyingTo = { id: ctxMsg.id, authorName: ctxMsg.author.global_name || ctxMsg.author.username };
  replyToName.textContent = replyingTo.authorName;
  replyBar.classList.remove('hidden');
  messageInput.focus();
});
replyCancel?.addEventListener('click', () => {
  replyingTo = null;
  replyBar.classList.add('hidden');
});

// ── Add reaction (quick picker) ────────────────────────────────
ctxReact?.addEventListener('click', e => {
  if (!ctxMsg) return;
  ctxMenu.classList.add('hidden');
  const msgEl = messagesEl.querySelector(`[data-msg-id="${ctxMsg.id}"]`);
  if (!msgEl) return;

  quickReact.innerHTML = '';
  for (const em of QUICK_EMOJIS) {
    const btn = document.createElement('button');
    btn.className = 'quick-react-btn';
    btn.textContent = em;
    btn.addEventListener('click', async () => {
      quickReact.classList.add('hidden');
      await doReact(ctxMsg.id, S.currentChannelId, em);
    });
    quickReact.appendChild(btn);
  }
  // "more" button opens full emoji picker
  const more = document.createElement('button');
  more.className = 'quick-react-more';
  more.textContent = '+';
  more.title = 'More emojis';
  more.addEventListener('click', () => {
    quickReact.classList.add('hidden');
    renderEmojiPickerForReact(ctxMsg.id, S.currentChannelId);
  });
  quickReact.appendChild(more);

  const rect = msgEl.getBoundingClientRect();
  positionPopup(quickReact, rect.left + 60, rect.top);
});

async function doReact(msgId, channelId, emoji) {
  try {
    await invoke('add_reaction', { channelId, messageId: msgId, emoji });
  } catch(e) { console.error('react:', e); }
}

function renderEmojiPickerForReact(msgId, channelId) {
  if (!emojiPicker) return;
  emojiPicker._reactMode = { msgId, channelId };
  emojiPicker.classList.remove('hidden');
  renderEmojiPicker(true);
}

// ── Edit ──────────────────────────────────────────────────────
ctxEdit?.addEventListener('click', () => {
  if (!ctxMsg) return;
  ctxMenu.classList.add('hidden');
  startEdit(ctxMsg);
});

function startEdit(msg) {
  editingMsgId = msg.id;
  messageInput.value = msg.content;
  editBar.classList.remove('hidden');
  replyBar.classList.add('hidden');
  replyingTo = null;
  messageInput.focus();
  messageInput.placeholder = 'Edit message… (Enter to save, Esc to cancel)';
}

editCancel?.addEventListener('click', cancelEdit);
function cancelEdit() {
  editingMsgId = null;
  messageInput.value = '';
  editBar.classList.add('hidden');
  messageInput.placeholder = messageInput.dataset.placeholder || 'Message…';
}

// ── Delete ────────────────────────────────────────────────────
ctxDelete?.addEventListener('click', async () => {
  if (!ctxMsg) return;
  ctxMenu.classList.add('hidden');
  if (!confirm('Delete this message?')) return;
  try {
    await invoke('delete_message', { channelId: S.currentChannelId, messageId: ctxMsg.id });
    // remove from local cache immediately
    if (S.messages[S.currentChannelId]) {
      S.messages[S.currentChannelId] = S.messages[S.currentChannelId].filter(m => m.id !== ctxMsg.id);
    }
    messagesEl.querySelector(`[data-msg-id="${ctxMsg.id}"]`)?.remove();
  } catch(e) { console.error('delete:', e); }
});

// ── Hover action buttons ──────────────────────────────────────
messagesEl.addEventListener('mouseover', e => {
  const msgEl = e.target.closest('.message');
  if (!msgEl || msgEl.querySelector('.msg-hover-actions')) return;
  const msgId = msgEl.dataset.msgId;
  const msgs = S.messages[S.currentChannelId] || [];
  const msg = msgs.find(m => m.id === msgId);
  if (!msg) return;

  const actions = document.createElement('div');
  actions.className = 'msg-hover-actions';

  // react
  const reactBtn = document.createElement('button');
  reactBtn.className = 'msg-action-btn'; reactBtn.title = 'Add reaction'; reactBtn.textContent = '😀';
  reactBtn.addEventListener('click', e => {
    e.stopPropagation();
    ctxMsg = msg;
    const rect = reactBtn.getBoundingClientRect();
    quickReact.innerHTML = '';
    for (const em of QUICK_EMOJIS) {
      const btn = document.createElement('button');
      btn.className = 'quick-react-btn'; btn.textContent = em;
      btn.addEventListener('click', async () => {
        quickReact.classList.add('hidden');
        await doReact(msg.id, S.currentChannelId, em);
      });
      quickReact.appendChild(btn);
    }
    positionPopup(quickReact, rect.left, rect.top - 50);
  });
  actions.appendChild(reactBtn);

  // reply
  const replyBtn = document.createElement('button');
  replyBtn.className = 'msg-action-btn'; replyBtn.title = 'Reply';
  replyBtn.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor"><path d="M10 9V5l-7 7 7 7v-4.1c5 0 8.5 1.6 11 5.1-1-5-4-10-11-11z"/></svg>';
  replyBtn.addEventListener('click', e => {
    e.stopPropagation();
    replyingTo = { id: msg.id, authorName: msg.author.global_name || msg.author.username };
    replyToName.textContent = replyingTo.authorName;
    replyBar.classList.remove('hidden');
    messageInput.focus();
  });
  actions.appendChild(replyBtn);

  // edit (own messages only)
  if (msg.author.id === S.me?.id) {
    const editBtn = document.createElement('button');
    editBtn.className = 'msg-action-btn'; editBtn.title = 'Edit';
    editBtn.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor"><path d="M3 17.25V21h3.75L17.81 9.94l-3.75-3.75L3 17.25zM20.71 7.04a1 1 0 000-1.41l-2.34-2.34a1 1 0 00-1.41 0l-1.83 1.83 3.75 3.75 1.83-1.83z"/></svg>';
    editBtn.addEventListener('click', e => { e.stopPropagation(); startEdit(msg); });
    actions.appendChild(editBtn);
  }

  msgEl.appendChild(actions);
});

messagesEl.addEventListener('mouseout', e => {
  const msgEl = e.target.closest('.message');
  if (msgEl && !msgEl.contains(e.relatedTarget)) {
    msgEl.querySelector('.msg-hover-actions')?.remove();
  }
});
function onNewMessage(msg) {
  const ch = msg.channel_id;
  if (!S.messages[ch]) S.messages[ch] = [];
  if (S.messages[ch].some(m => m.id === msg.id)) return;
  S.messages[ch].push(msg);
  if (ch !== S.currentChannelId) return;
  const msgs = S.messages[ch];
  const prev = msgs[msgs.length-2]||null;
  const prevTs = prev ? new Date(prev.timestamp) : null;
  messagesEl.querySelector('.empty-state')?.remove();
  messagesEl.appendChild(buildMessageEl(msg, prev?.author?.id||null, prevTs));
  scrollToBottom();
}
function onDeleteMessage({ id, channel_id }) {
  if (S.messages[channel_id]) S.messages[channel_id] = S.messages[channel_id].filter(m => m.id !== id);
  messagesEl.querySelector(`[data-msg-id="${id}"]`)?.remove();
}

// ── Input + media upload ──────────────────────────────────────
const uploadBtn = $('upload-btn');
const fileInput = $('file-input');

uploadBtn?.addEventListener('click', () => fileInput?.click());
fileInput?.addEventListener('change', async () => {
  const file = fileInput.files[0];
  if (!file || !S.currentChannelId) return;
  fileInput.value = '';
  if (file.size > 25 * 1024 * 1024) { alert('File too large (max 25MB)'); return; }
  const content = messageInput.value.trim();
  messageInput.value = '';
  // read as base64
  const reader = new FileReader();
  reader.onload = async () => {
    const base64 = reader.result.split(',')[1];
    try {
      await invoke('send_file', {
        channelId: S.currentChannelId,
        content,
        filename: file.name,
        fileBase64: base64,
        mimeType: file.type || 'application/octet-stream',
      });
    } catch(e) { console.error('upload:', e); }
  };
  reader.readAsDataURL(file);
});

// ── Autocomplete (@ and #) ────────────────────────────────────
const autocomplete = $('autocomplete');
let acType = null; // '@' or '#'
let acQuery = '';

messageInput.addEventListener('input', handleAutocomplete);
messageInput.addEventListener('keydown', e => {
  if (!autocomplete || autocomplete.classList.contains('hidden')) {
    if (e.key === 'Escape' && editingMsgId) { cancelEdit(); return; }
    if (e.key === 'Escape' && replyingTo) { replyingTo = null; replyBar.classList.add('hidden'); return; }

    if (e.key === 'Enter' && !e.shiftKey && S.currentChannelId) {
      const content = messageInput.value.trim();
      if (!content) return;

      if (editingMsgId) {
        // save edit
        const mid = editingMsgId;
        cancelEdit();
        invoke('edit_message', { channelId: S.currentChannelId, messageId: mid, content })
          .then(updated => {
            // update local cache
            const msgs = S.messages[S.currentChannelId];
            if (msgs) {
              const idx = msgs.findIndex(m => m.id === mid);
              if (idx >= 0) { msgs[idx] = updated; renderMessages(S.currentChannelId); }
            }
          }).catch(console.error);
      } else {
        // normal send (with optional reply)
        messageInput.value = '';
        const payload = { channelId: S.currentChannelId, content };
        if (replyingTo) {
          payload.messageReference = replyingTo.id;
          replyingTo = null;
          replyBar.classList.add('hidden');
        }
        invoke(payload.messageReference ? 'send_reply' : 'send_message', payload).catch(console.error);
      }
    }
    return;
  }
  const items = autocomplete.querySelectorAll('.ac-item');
  const active = autocomplete.querySelector('.ac-item.active');
  if (e.key === 'ArrowDown') {
    e.preventDefault();
    const next = active ? active.nextElementSibling || items[0] : items[0];
    active?.classList.remove('active'); next?.classList.add('active');
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    const prev = active ? active.previousElementSibling || items[items.length-1] : items[items.length-1];
    active?.classList.remove('active'); prev?.classList.add('active');
  } else if (e.key === 'Enter' || e.key === 'Tab') {
    const sel = autocomplete.querySelector('.ac-item.active') || items[0];
    if (sel) { e.preventDefault(); insertCompletion(sel.dataset.value, sel.dataset.display); }
  } else if (e.key === 'Escape') {
    hideAutocomplete();
  }
});

async function handleAutocomplete() {
  const val = messageInput.value;
  const cursor = messageInput.selectionStart;
  const before = val.slice(0, cursor);

  // detect @ or # trigger
  const atMatch = before.match(/@(\w*)$/);
  const hashMatch = before.match(/#(\w*)$/);
  const colonMatch = before.match(/:(\w+)$/);

  if (atMatch) {
    acType = '@'; acQuery = atMatch[1];
    await showMentions(acQuery);
  } else if (hashMatch) {
    acType = '#'; acQuery = hashMatch[1];
    showChannelAc(acQuery);
  } else if (colonMatch) {
    acType = ':'; acQuery = colonMatch[1];
    showEmojiAc(acQuery);
  } else {
    hideAutocomplete();
  }
}

async function showMentions(query) {
  if (!S.currentGuildId || S.currentGuildId === '') { hideAutocomplete(); return; }
  let members = S.members;
  if (query.length > 0 && S.currentGuildId) {
    try { members = await invoke('get_members', { guildId: S.currentGuildId, query, limit: 10 }); } catch(_) {}
  }
  const filtered = (members||[]).filter(m => {
    const nick = m.nick || '';
    const user = m.user || {};
    const name = nick || user.global_name || user.username || '';
    return !query || name.toLowerCase().includes(query.toLowerCase());
  }).slice(0, 10);

  if (!filtered.length) { hideAutocomplete(); return; }
  showAutocomplete(filtered.map(m => {
    const user = m.user || {};
    const name = m.nick || user.global_name || user.username || 'Unknown';
    const av = avatarUrl(user.id, user.avatar, 24);
    return { value: `<@${user.id}>`, display: name,
      html: `<img src="${av}" class="ac-avatar" onerror="this.style.display='none'">${esc(name)}` };
  }));
}

function showChannelAc(query) {
  const chs = S.channels.filter(c => [0,5].includes(c.type) && (!query || (c.name||'').toLowerCase().includes(query.toLowerCase()))).slice(0,10);
  if (!chs.length) { hideAutocomplete(); return; }
  showAutocomplete(chs.map(c => ({
    value: `<#${c.id}>`, display: c.name||'',
    html: `<span style="opacity:.6">#</span>${esc(c.name||'')}`,
  })));
}

function showEmojiAc(query) {
  const results = [];
  // standard Discord emoji names
  const stdEmoji = [':smile:','😊',':heart:','❤️',':thumbsup:','👍',':fire:','🔥',':sob:','😭',
    ':joy:','😂',':thinking:','🤔',':ok_hand:','👌',':clap:','👏',':eyes:','👀',':wave:','👋',
    ':skull:','💀',':star:','⭐',':100:','💯',':rocket:','🚀',':sparkles:','✨'];
  for (let i = 0; i < stdEmoji.length; i += 2) {
    const name = stdEmoji[i].replace(/:/g,'');
    const char = stdEmoji[i+1];
    if (!query || name.includes(query.toLowerCase())) {
      results.push({ value: char, display: name, html: `${char} ${name}` });
    }
  }
  // server emojis
  const gEmojis = S.guildEmojis[S.currentGuildId] || [];
  for (const em of gEmojis) {
    if (!query || (em.name||'').toLowerCase().includes(query.toLowerCase())) {
      const ext = em.animated ? 'gif' : 'png';
      const val = `<:${em.name}:${em.id}>`;
      results.push({ value: val, display: em.name||'',
        html: `<img src="https://cdn.discordapp.com/emojis/${em.id}.${ext}?size=16" class="ac-emoji"> ${esc(em.name||'')}` });
    }
    if (results.length >= 10) break;
  }
  if (!results.length) { hideAutocomplete(); return; }
  showAutocomplete(results.slice(0,10));
}

function showAutocomplete(items) {
  if (!autocomplete) return;
  autocomplete.innerHTML = '';
  for (const item of items) {
    const el = document.createElement('div');
    el.className = 'ac-item';
    el.dataset.value = item.value;
    el.dataset.display = item.display;
    el.innerHTML = item.html;
    el.addEventListener('click', () => insertCompletion(item.value, item.display));
    autocomplete.appendChild(el);
  }
  if (items.length) autocomplete.children[0]?.classList.add('active');
  autocomplete.classList.remove('hidden');
}

function insertCompletion(value, display) {
  const val = messageInput.value;
  const cursor = messageInput.selectionStart;
  const before = val.slice(0, cursor);
  const after = val.slice(cursor);
  const replaced = before.replace(/[@#:]\w*$/, value + ' ');
  messageInput.value = replaced + after;
  messageInput.focus();
  const pos = replaced.length;
  messageInput.setSelectionRange(pos, pos);
  hideAutocomplete();
}

function hideAutocomplete() {
  autocomplete?.classList.add('hidden');
  acType = null;
}

// ── Emoji picker ──────────────────────────────────────────────
const emojiBtn = $('emoji-btn');
const emojiPicker = $('emoji-picker');

emojiBtn?.addEventListener('click', e => {
  e.stopPropagation();
  if (!emojiPicker) return;
  emojiPicker.classList.toggle('hidden');
  if (!emojiPicker.classList.contains('hidden')) renderEmojiPicker();
});
document.addEventListener('click', () => emojiPicker?.classList.add('hidden'));
emojiPicker?.addEventListener('click', e => e.stopPropagation());

function renderEmojiPicker() {
  if (!emojiPicker) return;
  emojiPicker.innerHTML = '';

  // standard emojis
  const standard = [
    ['😀','😂','😭','😊','😍','🥰','😎','🤔','😴','🥱'],
    ['👍','👎','❤️','🔥','✨','💯','🎉','🤣','😱','🥺'],
    ['👋','🙏','💪','🤝','👀','💀','🫡','🫣','🤌','😤'],
    ['🚀','⭐','💫','🌟','🎊','🎈','🎁','🏆','💎','🌈'],
  ];
  const stdDiv = document.createElement('div');
  stdDiv.innerHTML = '<div class="emoji-section-title">Standard</div>';
  const stdGrid = document.createElement('div');
  stdGrid.className = 'emoji-grid';
  for (const row of standard) for (const em of row) {
    const btn = document.createElement('button');
    btn.className = 'emoji-btn-item'; btn.textContent = em; btn.title = em;
    btn.addEventListener('click', () => insertEmoji(em));
    stdGrid.appendChild(btn);
  }
  stdDiv.appendChild(stdGrid);
  emojiPicker.appendChild(stdDiv);

  // server emojis
  const gEmojis = S.guildEmojis[S.currentGuildId] || [];
  if (gEmojis.length) {
    const servDiv = document.createElement('div');
    servDiv.innerHTML = '<div class="emoji-section-title">Server Emojis</div>';
    const servGrid = document.createElement('div');
    servGrid.className = 'emoji-grid';
    for (const em of gEmojis) {
      const btn = document.createElement('button');
      btn.className = 'emoji-btn-item';
      btn.title = em.name||'';
      const ext = em.animated ? 'gif' : 'png';
      btn.innerHTML = `<img src="https://cdn.discordapp.com/emojis/${em.id}.${ext}?size=24">`;
      btn.addEventListener('click', () => insertEmoji(`<:${em.name}:${em.id}>`));
      servGrid.appendChild(btn);
    }
    servDiv.appendChild(servGrid);
    emojiPicker.appendChild(servDiv);
  }
}

function insertEmoji(emoji) {
  const pos = messageInput.selectionStart;
  const val = messageInput.value;
  messageInput.value = val.slice(0, pos) + emoji + val.slice(pos);
  messageInput.focus();
  const newPos = pos + emoji.length;
  messageInput.setSelectionRange(newPos, newPos);
  emojiPicker?.classList.add('hidden');
}

// ── Helpers ───────────────────────────────────────────────────
function avatarUrl(userId, hash, size) {
  if (hash) return `https://cdn.discordapp.com/avatars/${userId}/${hash}.png?size=${size}`;
  const idx = parseInt(userId||'0', 10) % 6;
  return `https://cdn.discordapp.com/embed/avatars/${idx}.png`;
}
function dmDisplayName(ch) {
  if (ch.type===1) { const r=(ch.recipients||[])[0]; return r?(r.global_name||r.username):'DM'; }
  if (ch.type===3) { return ch.name || (ch.recipients||[]).map(r=>r.global_name||r.username).join(', ') || 'Group DM'; }
  return ch.name||'DM';
}
function dmAvatarUrl(ch) {
  if (ch.type===1) { const r=(ch.recipients||[])[0]; if(r) return avatarUrl(r.id,r.avatar,32); }
  if (ch.type===3&&ch.icon) return `https://cdn.discordapp.com/channel-icons/${ch.id}/${ch.icon}.png?size=32`;
  return letterAvatar(dmDisplayName(ch));
}
function letterAvatar(name) {
  const letter = (name||'?')[0].toUpperCase();
  const palette = ['#1a72e8','#2fb87a','#ef5561','#e8a33d','#54abff','#eb459e','#9c59d1'];
  const color = palette[letter.charCodeAt(0)%palette.length];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><circle cx="20" cy="20" r="20" fill="${color}"/><text x="20" y="27" text-anchor="middle" font-size="18" font-family="system-ui" font-weight="bold" fill="white">${letter}</text></svg>`;
  return 'data:image/svg+xml;base64,' + btoa(unescape(encodeURIComponent(svg)));
}
function esc(s) { return String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;'); }
function fmtTime(d) { return d.toLocaleTimeString([], {hour:'2-digit',minute:'2-digit'}); }
function fmtContent(text) {
  if (!text) return '';
  let s = esc(text);
  s = s.replace(/(https?:\/\/[^\s<>"]+)/g, '<a href="$1" target="_blank">$1</a>');
  s = s.replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>');
  s = s.replace(/\*(.+?)\*/g, '<em>$1</em>');
  s = s.replace(/`([^`\n]+)`/g, '<code>$1</code>');
  s = s.replace(/&lt;@!?(\d+)&gt;/g, '<span class="mention">@user</span>');
  s = s.replace(/&lt;#(\d+)&gt;/g, () => {
    const id = RegExp.$1;
    const ch = S.channels.find(c=>c.id===id);
    return `<span class="mention">#${esc(ch?.name||id)}</span>`;
  });
  s = s.replace(/&lt;a?:(\w+):(\d+)&gt;/g, (_, name, id) => {
    return `<img src="https://cdn.discordapp.com/emojis/${id}.png?size=20" class="inline-emoji" title="${esc(name)}">`;
  });
  s = s.replace(/\n/g, '<br>');
  return s;
}
function emptyState(prefix, name, sub) {
  return '<div class="empty-state">'
    + '<div style="font-size:48px">'+(prefix==='@'?'💬':'#')+'</div>'
    + '<h2>'+esc(prefix)+esc(name)+'</h2>'
    + '<p>'+esc(sub)+'</p>'
    + '</div>';
}
function scrollToBottom() { messagesEl.scrollTop = messagesEl.scrollHeight; }

// ── Start ─────────────────────────────────────────────────────
boot().catch(err => {
  document.body.innerHTML = '<div style="color:red;padding:20px;font-size:16px">Boot error: ' + err + '</div>';
});
