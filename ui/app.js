// Kordite frontend - communicates with Rust backend via Tauri invoke()
const { invoke, event } = window.__TAURI__;

// ── State ─────────────────────────────────────────────────────
const state = {
  me: null,
  guilds: [],
  dms: [],
  currentGuildId: null,  // null = not selected, '' = DM view
  channels: [],
  currentChannelId: null,
  messages: {},          // { channelId: Message[] }
  loadingChannel: false,
};

// ── DOM refs ──────────────────────────────────────────────────
const $ = id => document.getElementById(id);
const loginScreen  = $('login-screen');
const app          = $('app');
const tokenInput   = $('token-input');
const loginBtn     = $('login-btn');
const loginError   = $('login-error');
const guildList    = $('guild-list');
const homeBtn      = $('home-btn');
const sidebarTitle = $('sidebar-title');
const channelList  = $('channel-list');
const userAvatar   = $('user-avatar');
const userName     = $('user-name');
const logoutBtn    = $('logout-btn');
const chatPrefix   = $('chat-prefix');
const chatName     = $('chat-name');
const messagesEl   = $('messages');
const messageInput = $('message-input');

// ── Boot ──────────────────────────────────────────────────────
async function boot() {
  // check for saved token
  try {
    const token = await invoke('check_saved_token');
    if (token) {
      showApp();
      await loadInitialData(token);
    }
  } catch (e) {
    console.log('no saved token');
  }

  // gateway events
  await event.listen('message_create', e => onNewMessage(e.payload));
  await event.listen('message_delete', e => onDeleteMessage(e.payload));
  await event.listen('gateway_ready', () => console.log('gateway ready'));
}

// ── Login ─────────────────────────────────────────────────────
loginBtn.addEventListener('click', doLogin);
tokenInput.addEventListener('keydown', e => { if (e.key === 'Enter') doLogin(); });

async function doLogin() {
  const token = tokenInput.value.trim();
  if (!token) return;

  loginBtn.disabled = true;
  loginBtn.textContent = 'Connecting…';
  loginError.classList.add('hidden');

  try {
    const me = await invoke('login', { token });
    state.me = me;
    showApp();
    await loadInitialData(token);
  } catch (err) {
    loginError.textContent = typeof err === 'string' ? err : 'Login failed';
    loginError.classList.remove('hidden');
    loginBtn.disabled = false;
    loginBtn.textContent = 'Log In';
  }
}

function showApp() {
  loginScreen.classList.add('hidden');
  app.classList.remove('hidden');
}

async function loadInitialData() {
  try {
    state.me = await invoke('get_me');
    renderUserPanel();
  } catch(e) {}

  try {
    state.guilds = await invoke('get_guilds');
    renderGuilds();
  } catch(e) {}

  try {
    state.dms = await invoke('get_dms');
  } catch(e) {}
}

// ── Logout ────────────────────────────────────────────────────
logoutBtn.addEventListener('click', async () => {
  await invoke('logout');
  location.reload();
});

// ── User panel ────────────────────────────────────────────────
function renderUserPanel() {
  if (!state.me) return;
  const me = state.me;
  userName.textContent = me.global_name || me.username;
  const avatarUrl = me.avatar
    ? `https://cdn.discordapp.com/avatars/${me.id}/${me.avatar}.png?size=64`
    : defaultAvatar(me.id);
  userAvatar.src = avatarUrl;
  userAvatar.onerror = () => { userAvatar.src = letterAvatar(me.username); };
}

// ── Guilds ────────────────────────────────────────────────────
function renderGuilds() {
  guildList.innerHTML = '';
  for (const guild of state.guilds) {
    const item = document.createElement('div');
    item.className = 'rail-item';
    item.setAttribute('title', guild.name);
    if (state.currentGuildId === guild.id) item.classList.add('selected');

    const icon = document.createElement('div');
    icon.className = 'rail-icon';

    if (guild.icon) {
      const img = document.createElement('img');
      img.src = `https://cdn.discordapp.com/icons/${guild.id}/${guild.icon}.png?size=64`;
      img.alt = guild.name;
      img.onerror = () => { icon.textContent = guildLetter(guild.name); };
      icon.appendChild(img);
    } else {
      icon.textContent = guildLetter(guild.name);
    }

    item.appendChild(icon);
    item.addEventListener('click', () => openGuild(guild.id));
    guildList.appendChild(item);
  }
}

function guildLetter(name) {
  // discord-style abbreviation: take first letter of each word
  const words = name.split(/\s+/).filter(Boolean);
  if (words.length === 1) return words[0].charAt(0).toUpperCase();
  return words.slice(0,2).map(w => w.charAt(0).toUpperCase()).join('');
}

// ── Home / DMs ────────────────────────────────────────────────
homeBtn.addEventListener('click', openDMs);

async function openDMs() {
  state.currentGuildId = '';
  state.channels = state.dms.length ? state.dms : await invoke('get_dms').catch(() => []);
  state.dms = state.channels;
  state.currentChannelId = null;

  homeBtn.classList.add('selected');
  document.querySelectorAll('#guild-list .rail-item').forEach(el => el.classList.remove('selected'));

  sidebarTitle.textContent = 'Direct Messages';
  renderChannels();
  chatPrefix.textContent = '';
  chatName.textContent = 'Direct Messages';
  messagesEl.innerHTML = '<div class="empty-state"><h2>Direct Messages</h2><p>Select a conversation</p></div>';
  messageInput.disabled = true;
}

// ── Guild channels ────────────────────────────────────────────
async function openGuild(guildId) {
  state.currentGuildId = guildId;
  state.currentChannelId = null;

  homeBtn.classList.remove('selected');
  document.querySelectorAll('#guild-list .rail-item').forEach(el => {
    el.classList.toggle('selected',
      el.getAttribute('title') === state.guilds.find(g => g.id === guildId)?.name);
  });

  const guild = state.guilds.find(g => g.id === guildId);
  sidebarTitle.textContent = guild?.name || '';

  channelList.innerHTML = '<div class="loading">Loading…</div>';
  chatName.textContent = 'Select a channel';
  chatPrefix.textContent = '#';
  messagesEl.innerHTML = '';
  messageInput.disabled = true;

  try {
    state.channels = await invoke('get_channels', { guildId });
    renderChannels();
  } catch(e) {
    channelList.innerHTML = '<div class="loading">Failed to load channels</div>';
  }
}

function renderChannels() {
  channelList.innerHTML = '';
  const inDM = state.currentGuildId === '';

  if (inDM) {
    for (const ch of state.channels) {
      const name = dmName(ch);
      const row = document.createElement('div');
      row.className = 'dm-row';
      if (ch.id === state.currentChannelId) row.classList.add('selected');

      const avatarEl = document.createElement('img');
      avatarEl.className = 'dm-avatar';
      avatarEl.src = dmAvatar(ch);
      avatarEl.onerror = () => { avatarEl.src = letterAvatar(name); };

      const nameEl = document.createElement('div');
      nameEl.className = 'dm-name';
      nameEl.textContent = name;

      row.appendChild(avatarEl);
      row.appendChild(nameEl);
      row.addEventListener('click', () => openChannel(ch.id, name, true));
      channelList.appendChild(row);
    }
    return;
  }

  // guild channels - show categories
  let lastCategory = null;
  const textTypes = new Set([0, 1, 3, 5]);

  for (const ch of state.channels) {
    if (ch.type === 4) {
      // category header
      const cat = document.createElement('div');
      cat.className = 'channel-category';
      cat.textContent = ch.name || '';
      channelList.appendChild(cat);
      lastCategory = ch.id;
      continue;
    }
    if (!textTypes.has(ch.type)) continue;

    const row = document.createElement('div');
    row.className = 'channel-row';
    if (ch.id === state.currentChannelId) row.classList.add('selected');

    const icon = document.createElement('span');
    icon.className = 'ch-icon';
    icon.textContent = ch.type === 5 ? '📢' : '#';

    const nameEl = document.createElement('span');
    nameEl.className = 'ch-name';
    nameEl.textContent = ch.name || 'unknown';

    row.appendChild(icon);
    row.appendChild(nameEl);
    row.addEventListener('click', () => openChannel(ch.id, ch.name || '', false));
    channelList.appendChild(row);
  }
}

// ── Open channel ──────────────────────────────────────────────
async function openChannel(channelId, name, isDM) {
  state.currentChannelId = channelId;
  state.loadingChannel = true;

  chatPrefix.textContent = isDM ? '@' : '#';
  chatName.textContent = name;
  messageInput.placeholder = `Message ${isDM ? '@' : '#'}${name}`;
  messageInput.disabled = false;

  // highlight selected
  document.querySelectorAll('.channel-row, .dm-row').forEach(el => el.classList.remove('selected'));
  event.emit && null; // no-op

  // re-render to show selection
  renderChannels();

  // show cached or load
  if (state.messages[channelId]) {
    renderMessages(channelId);
  } else {
    messagesEl.innerHTML = '<div class="loading">Loading messages…</div>';
    try {
      const msgs = await invoke('get_messages', { channelId });
      state.messages[channelId] = msgs;
      renderMessages(channelId);
    } catch(e) {
      messagesEl.innerHTML = `<div class="loading">Failed to load messages</div>`;
    }
  }
  state.loadingChannel = false;
}

// ── Render messages ───────────────────────────────────────────
function renderMessages(channelId) {
  const msgs = state.messages[channelId] || [];
  messagesEl.innerHTML = '';

  if (msgs.length === 0) {
    const name = chatName.textContent;
    messagesEl.innerHTML = `
      <div class="empty-state">
        <h2>${chatPrefix.textContent}${name}</h2>
        <p>No messages here yet. Say hello!</p>
      </div>`;
    return;
  }

  let lastAuthorId = null;
  let lastTimestamp = null;

  for (const msg of msgs) {
    const myId = state.me?.id;
    const isMention = msg.mention_everyone ||
      (msg.mentions || []).some(u => u.id === myId);

    const ts = new Date(msg.timestamp);
    const timeDiff = lastTimestamp ? (ts - lastTimestamp) / 1000 / 60 : 999;
    const grouped = msg.author.id === lastAuthorId && timeDiff < 5;

    const el = document.createElement('div');
    el.className = 'message' + (isMention ? ' mention' : '') + (grouped ? ' grouped' : '');
    el.dataset.msgId = msg.id;

    const avatarUrl = msg.author.avatar
      ? `https://cdn.discordapp.com/avatars/${msg.author.id}/${msg.author.avatar}.png?size=40`
      : defaultAvatar(msg.author.id);

    const displayName = msg.member?.nick || msg.author.global_name || msg.author.username;

    el.innerHTML = `
      <img class="msg-avatar" src="${avatarUrl}" alt="${escHtml(displayName)}"
           onerror="this.src='${letterAvatar(displayName)}'">
      <div class="msg-body">
        <div class="msg-header">
          <span class="msg-author">${escHtml(displayName)}</span>
          <span class="msg-time">${formatTime(ts)}</span>
        </div>
        <div class="msg-content">${formatContent(msg.content)}</div>
        ${msg.attachments?.map(a =>
          `<div class="msg-attachment">📎 <a href="${a.url}" target="_blank">${escHtml(a.filename)}</a></div>`
        ).join('') || ''}
      </div>`;

    messagesEl.appendChild(el);
    lastAuthorId = msg.author.id;
    lastTimestamp = ts;
  }

  scrollToBottom();
}

// ── Gateway events ────────────────────────────────────────────
function onNewMessage(msg) {
  const ch = msg.channel_id;
  if (!state.messages[ch]) state.messages[ch] = [];
  // avoid duplicates
  if (state.messages[ch].some(m => m.id === msg.id)) return;
  state.messages[ch].push(msg);
  if (ch === state.currentChannelId) {
    appendMessage(msg);
    scrollToBottom();
  }
}

function appendMessage(msg) {
  const myId = state.me?.id;
  const isMention = msg.mention_everyone ||
    (msg.mentions || []).some(u => u.id === myId);

  const msgs = state.messages[msg.channel_id] || [];
  const idx = msgs.indexOf(msg);
  const prev = idx > 0 ? msgs[idx - 1] : null;
  const ts = new Date(msg.timestamp);
  const prevTs = prev ? new Date(prev.timestamp) : null;
  const timeDiff = prevTs ? (ts - prevTs) / 1000 / 60 : 999;
  const grouped = prev && prev.author.id === msg.author.id && timeDiff < 5;

  const avatarUrl = msg.author.avatar
    ? `https://cdn.discordapp.com/avatars/${msg.author.id}/${msg.author.avatar}.png?size=40`
    : defaultAvatar(msg.author.id);

  const displayName = msg.member?.nick || msg.author.global_name || msg.author.username;

  const el = document.createElement('div');
  el.className = 'message' + (isMention ? ' mention' : '') + (grouped ? ' grouped' : '');
  el.dataset.msgId = msg.id;
  el.innerHTML = `
    <img class="msg-avatar" src="${avatarUrl}" alt=""
         onerror="this.src='${letterAvatar(displayName)}'">
    <div class="msg-body">
      <div class="msg-header">
        <span class="msg-author">${escHtml(displayName)}</span>
        <span class="msg-time">${formatTime(ts)}</span>
      </div>
      <div class="msg-content">${formatContent(msg.content)}</div>
      ${msg.attachments?.map(a =>
        `<div class="msg-attachment">📎 <a href="${a.url}" target="_blank">${escHtml(a.filename)}</a></div>`
      ).join('') || ''}
    </div>`;

  // remove empty state if present
  const empty = messagesEl.querySelector('.empty-state');
  if (empty) empty.remove();

  messagesEl.appendChild(el);
}

function onDeleteMessage({ id, channel_id }) {
  if (state.messages[channel_id]) {
    state.messages[channel_id] = state.messages[channel_id].filter(m => m.id !== id);
  }
  const el = messagesEl.querySelector(`[data-msg-id="${id}"]`);
  if (el) el.remove();
}

// ── Send message ──────────────────────────────────────────────
messageInput.addEventListener('keydown', async e => {
  if (e.key !== 'Enter' || e.shiftKey) return;
  const content = messageInput.value.trim();
  if (!content || !state.currentChannelId) return;
  messageInput.value = '';
  try {
    await invoke('send_message', { channelId: state.currentChannelId, content });
  } catch(err) {
    console.error('send failed:', err);
  }
});

// ── Helpers ───────────────────────────────────────────────────
function escHtml(str) {
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function formatTime(date) {
  return date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

function formatContent(text) {
  if (!text) return '';
  let s = escHtml(text);
  // linkify URLs
  s = s.replace(/(https?:\/\/[^\s<>"]+)/g, '<a href="$1" target="_blank">$1</a>');
  // bold **text**
  s = s.replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>');
  // italic *text*
  s = s.replace(/\*(.+?)\*/g, '<em>$1</em>');
  // inline code `text`
  s = s.replace(/`([^`]+)`/g, '<code>$1</code>');
  // mentions <@id>
  s = s.replace(/&lt;@!?(\d+)&gt;/g, '<span style="color:var(--accent);background:rgba(26,114,232,.2);padding:0 2px;border-radius:3px;">@user</span>');
  // newlines
  s = s.replace(/\n/g, '<br>');
  return s;
}

function dmName(ch) {
  if (ch.name) return ch.name;
  if (ch.recipients && ch.recipients.length > 0) {
    if (ch.type === 1) {
      const r = ch.recipients[0];
      return r.global_name || r.username;
    }
    return ch.recipients.map(r => r.global_name || r.username).join(', ');
  }
  return 'Direct Message';
}

function dmAvatar(ch) {
  if (ch.type === 1 && ch.recipients?.[0]) {
    const r = ch.recipients[0];
    if (r.avatar) return `https://cdn.discordapp.com/avatars/${r.id}/${r.avatar}.png?size=32`;
    return defaultAvatar(r.id);
  }
  if (ch.type === 3 && ch.icon) {
    return `https://cdn.discordapp.com/channel-icons/${ch.id}/${ch.icon}.png?size=32`;
  }
  return letterAvatar(dmName(ch));
}

function defaultAvatar(userId) {
  const idx = (BigInt(userId || '0') >> 22n) % 6n;
  return `https://cdn.discordapp.com/embed/avatars/${idx}.png`;
}

function letterAvatar(name) {
  // generate a data-URL with the first letter as fallback
  const letter = (name || '?').charAt(0).toUpperCase();
  const colors = ['#1a72e8','#2fb87a','#ef5561','#e8a33d','#54abff','#eb459e','#9c59d1'];
  const color = colors[letter.charCodeAt(0) % colors.length];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40">
    <circle cx="20" cy="20" r="20" fill="${color}"/>
    <text x="20" y="27" text-anchor="middle" font-size="18" font-family="system-ui"
          font-weight="bold" fill="white">${letter}</text></svg>`;
  return 'data:image/svg+xml;base64,' + btoa(unescape(encodeURIComponent(svg)));
}

function scrollToBottom() {
  messagesEl.scrollTop = messagesEl.scrollHeight;
}

// ── Start ─────────────────────────────────────────────────────
boot();
