(function () {
  const byId = (model) => new Map(model.nodes.map((node) => [node.id, node]));
  const parentMap = (model) => byId(model);

  function ancestors(model, id) {
    const nodes = parentMap(model);
    const result = [];
    let node = nodes.get(id);
    while (node?.parent) {
      result.unshift(node.parent);
      node = nodes.get(node.parent);
    }
    return result;
  }

  function descendants(model, id) {
    const result = [];
    const queue = model.nodes.filter((node) => node.parent === id);
    while (queue.length) {
      const node = queue.shift();
      result.push(node.id);
      queue.push(...model.nodes.filter((child) => child.parent === node.id));
    }
    return result;
  }

  function hasChildren(model, id) {
    return model.nodes.some((node) => node.parent === id);
  }

  function makeFilter(model, filters = {}) {
    const nodes = byId(model);
    const ownMatch = new Map();
    for (const node of model.nodes) {
      const platformMatches = !filters.platform || node.platforms?.includes(filters.platform);
      const crateMatches = !filters.crate || (node.crate ?? '') === filters.crate;
      const boundaryMatches = !filters.boundary || node.boundary === filters.boundary;
      const linuxMode = filters.linuxOnly ?? 'all';
      const linuxMatches = linuxMode === 'all' ||
        (linuxMode === 'only' ? node.linuxOnly : !node.linuxOnly);
      ownMatch.set(node.id, platformMatches && crateMatches && boundaryMatches && linuxMatches);
    }
    const matchesBranch = (id, visiting = new Set()) => {
      if (visiting.has(id)) return false;
      visiting.add(id);
      if (ownMatch.get(id)) return true;
      const node = nodes.get(id);
      return model.nodes.some((child) => child.parent === node?.id && matchesBranch(child.id, visiting));
    };
    const matching = new Set(model.nodes.filter((node) => matchesBranch(node.id)).map((node) => node.id));
    return { matching, ownMatch };
  }

  function visibleNodes(model, state = {}) {
    const { matching } = makeFilter(model, state.filters);
    const expanded = new Set(state.expanded ?? []);
    const visible = new Set();
    const currentParent = state.level === 'module' ? (state.focusId ?? state.selectedId) : null;
    if (state.level === 'implementation') return [];

    if (currentParent) {
      visible.add(currentParent);
      const children = model.nodes.filter((node) => node.parent === currentParent && matching.has(node.id));
      children.forEach((node) => visible.add(node.id));
      const local = new Set([currentParent, ...children.map((node) => node.id)]);
      for (const edge of model.edges) {
        const from = nearestVisible(model, edge.from, local);
        const to = nearestVisible(model, edge.to, local);
        if (from && to && from !== to) continue;
        if (from && !to && !local.has(edge.to)) visible.add(edge.to);
        if (to && !from && !local.has(edge.from)) visible.add(edge.from);
      }
      return [...visible].map((id) => model.nodes.find((node) => node.id === id)).filter(Boolean);
    }

    const visit = (node) => {
      if (!matching.has(node.id)) return;
      visible.add(node.id);
      if (expanded.has(node.id)) {
        model.nodes.filter((child) => child.parent === node.id).forEach(visit);
      }
    };
    model.nodes.filter((node) => node.parent === null).forEach(visit);
    return [...visible].map((id) => model.nodes.find((node) => node.id === id));
  }

  function nearestVisible(model, id, visible) {
    const nodes = byId(model);
    let node = nodes.get(id);
    while (node) {
      if (visible.has(node.id)) return node.id;
      node = node.parent ? nodes.get(node.parent) : null;
    }
    return null;
  }

  function visibleEdges(model, state = {}) {
    const visible = new Set(visibleNodes(model, state).map((node) => node.id));
    const { ownMatch } = makeFilter(model, state.filters);
    const filtering = state.filters && Object.values(state.filters).some((value) =>
      value && value !== 'all');
    const groups = new Map();
    for (const edge of model.edges) {
      if (filtering && (!ownMatch.get(edge.from) || !ownMatch.get(edge.to))) continue;
      const from = nearestVisible(model, edge.from, visible);
      const to = nearestVisible(model, edge.to, visible);
      if (!from || !to || from === to) continue;
      const pair = [from, to].sort().join('\u0000');
      if (!groups.has(pair)) groups.set(pair, { key: pair, from, to, edges: [] });
      groups.get(pair).edges.push(edge);
    }
    return [...groups.values()];
  }

  function relationClass(model, edge, selectedId) {
    const selected = new Set([selectedId, ...descendants(model, selectedId)]);
    const from = selected.has(edge.from);
    const to = selected.has(edge.to);
    if (from && !to) return 'outgoing';
    if (to && !from) return 'incoming';
    return from && to ? 'internal' : 'unrelated';
  }

  function breadcrumbs(model, state = {}) {
    const nodes = byId(model);
    const crumbs = [{ level: 'overview', id: null, label: 'System overview' }];
    if (state.level === 'module' || state.level === 'implementation') {
      const focusId = state.focusId ?? state.selectedId;
      if (!focusId || !nodes.has(focusId)) return crumbs;
      const chain = [...ancestors(model, focusId), focusId];
      chain.forEach((id) => crumbs.push({
        level: id === focusId && state.level === 'implementation' ? 'implementation' : 'module',
        id,
        label: nodes.get(id)?.name ?? id,
      }));
      if (state.level === 'implementation') {
        crumbs.push({ level: 'implementation', id: focusId, label: 'Implementation' });
      }
    }
    return crumbs;
  }

  function expandAncestors(model, state, id) {
    const expanded = new Set(state.expanded ?? []);
    ancestors(model, id).forEach((ancestor) => expanded.add(ancestor));
    return [...expanded];
  }

  function navigateTo(state, level, focusId, selectedId = focusId) {
    return {
      ...state,
      level,
      focusId: focusId ?? null,
      selectedId: selectedId ?? null,
      selectedEdge: null,
    };
  }

  function selectNode(state, selectedId) {
    return { ...state, selectedId, selectedEdge: null };
  }

  function selectEdge(state, selectedEdge) {
    return { ...state, selectedEdge };
  }

  function closeSelection(state) {
    return { ...state, selectedId: null, selectedEdge: null };
  }

  function flowMatchesNode(model, flow, nodeId) {
    const related = new Set([nodeId, ...descendants(model, nodeId)]);
    return (flow.steps ?? []).some((step) => related.has(step.from) || related.has(step.to));
  }

  function cardBorderPoint(center, toward, width, height) {
    const dx = toward.x - center.x;
    const dy = toward.y - center.y;
    if (dx === 0 && dy === 0) return { x: center.x, y: center.y };
    const scale = Math.min(
      dx === 0 ? Infinity : width / 2 / Math.abs(dx),
      dy === 0 ? Infinity : height / 2 / Math.abs(dy),
    );
    return { x: center.x + dx * scale, y: center.y + dy * scale };
  }

  function search(model, query) {
    const q = String(query ?? '').trim().toLocaleLowerCase();
    if (!q) return [];
    const results = [];
    const add = (type, label, nodeId, citationId = null, sublabel = '') => {
      if (`${label} ${sublabel}`.toLocaleLowerCase().includes(q)) {
        results.push({ type, label, nodeId, citationId, sublabel });
      }
    };
    for (const node of model.nodes) {
      add('Modules', node.name, node.id, null, node.id);
      for (const library of node.libraries ?? []) {
        const value = typeof library === 'string' ? library : library.name ?? library.text ?? '';
        add('Libraries', value, node.id);
      }
      for (const dependency of node.dependencies ?? []) {
        add('Libraries', dependency.name ?? dependency.text, node.id);
      }
    }
    const citationOwners = new Map();
    const registerFacts = (ownerId, item) => {
      const register = (fact) => {
        if (!fact || typeof fact !== 'object') return;
        if (fact.cite) {
          for (const citationId of [].concat(fact.cite)) {
            if (!citationOwners.has(citationId)) citationOwners.set(citationId, ownerId);
          }
        }
      };
      for (const value of Object.values(item)) {
        if (Array.isArray(value)) value.forEach(register);
        else register(value);
      }
    };
    model.nodes.forEach((node) => registerFacts(node.id, node));
    model.edges.forEach((edge) => {
      registerFacts(edge.from, edge);
      registerFacts(edge.to, edge);
      for (const citationId of edge.tests ?? []) {
        if (!citationOwners.has(citationId)) citationOwners.set(citationId, edge.from);
      }
    });
    for (const flow of model.flows ?? []) {
      for (const step of flow.steps ?? []) {
        for (const citationId of [].concat(step.cite ?? [])) {
          if (!citationOwners.has(citationId)) citationOwners.set(citationId, step.from);
        }
      }
    }
    for (const [citationId, citation] of Object.entries(model.citations ?? {})) {
      const ownerId = citationOwners.get(citationId);
      if (!ownerId) continue;
      add('Files', citation.path, ownerId, citationId, citation.ref);
      add('Functions', citation.symbol, ownerId, citationId, citation.path);
      add('Functions', citation.ref, ownerId, citationId, citation.path);
    }
    const dedupe = new Set();
    return results.filter((result) => {
      const key = `${result.type}|${result.label}|${result.nodeId}|${result.citationId ?? ''}`;
      if (dedupe.has(key)) return false;
      dedupe.add(key);
      return true;
    });
  }

  function selectSearchResult(model, state, result) {
    const next = {
      ...state,
      level: 'overview',
      focusId: null,
      selectedId: result.nodeId,
      selectedEdge: null,
      expanded: expandAncestors(model, state, result.nodeId),
      filters: { crate: '', platform: '', boundary: '', linuxOnly: 'all' },
    };
    return { state: next, citationId: result.citationId ?? null };
  }

  function serializeHash(state = {}) {
    const params = new URLSearchParams();
    params.set('level', state.level ?? 'overview');
    if (state.focusId) params.set('focus', state.focusId);
    if (state.selectedId) params.set('selected', state.selectedId);
    if (state.selectedEdge) params.set('edge', state.selectedEdge);
    if (state.expanded?.length) params.set('expanded', [...new Set(state.expanded)].sort().join(','));
    return `#${params.toString()}`;
  }

  function parseHash(hash, model) {
    const params = new URLSearchParams(String(hash ?? '').replace(/^#/, ''));
    const valid = new Set(model.nodes.map((node) => node.id));
    const selected = params.get('selected');
    const requestedFocus = params.get('focus');
    const edge = params.get('edge');
    const requestedLevel = params.get('level');
    const level = ['overview', 'module', 'implementation'].includes(requestedLevel)
      ? requestedLevel : 'overview';
    const expanded = (params.get('expanded') ?? '').split(',').filter((id) => valid.has(id));
    const selectedId = valid.has(selected) ? selected : null;
    const focusId = valid.has(requestedFocus)
      ? requestedFocus
      : level !== 'overview' && selectedId ? selectedId : null;
    if (level !== 'overview' && !focusId) {
      return { level: 'overview', focusId: null, selectedId: null, selectedEdge: null, expanded };
    }
    const selectedEdge = model.edges.some((item) => item.id === edge) ? edge : null;
    return { level, focusId, selectedId, selectedEdge, expanded };
  }

  function hiddenCount(model, state = {}) {
    return model.nodes.length - visibleNodes(model, state).length;
  }

  globalThis.ArchNav = {
    ancestors, descendants, hasChildren, makeFilter, visibleNodes, visibleEdges,
    relationClass, breadcrumbs, expandAncestors, navigateTo, selectNode, selectEdge,
    closeSelection, flowMatchesNode, cardBorderPoint, search,
    selectSearchResult, serializeHash, parseHash, hiddenCount,
  };
})();
