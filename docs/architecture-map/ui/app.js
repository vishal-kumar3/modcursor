(function () {
  const model = window.ARCH_MODEL;
  const nav = globalThis.ArchNav;
  const NS = 'http://www.w3.org/2000/svg';
  const nodeById = new Map(model.nodes.map((node) => [node.id, node]));
  const edgeById = new Map(model.edges.map((edge) => [edge.id, edge]));
  const palette = ['#6b5bd2', '#178a79', '#d4693c', '#387cc3', '#a65383', '#78932c', '#987039', '#4b79a5'];
  const nodeKindColor = new Map(Object.keys(model.kinds).map((kind, i) => [kind, palette[i % palette.length]]));
  const boundaryColor = new Map(Object.keys(model.boundaries).map((name, i) => [name, palette[(i + 2) % palette.length]]));
  const edgeKindColor = new Map(Object.keys(model.edgeKinds).map((kind, i) => [kind, palette[(i + 1) % palette.length]]));
  const edgeKindIndex = new Map(Object.keys(model.edgeKinds).map((kind, i) => [kind, i]));
  const CARD_WIDTH = 190;
  const CARD_HEIGHT = 94;
  const CARD_GAP_X = 22;
  const CARD_GAP_Y = 24;
  const GROUP_PADDING = 14;
  const state = {
    ...nav.parseHash(location.hash, model),
    filters: { crate: '', platform: '', boundary: '', linuxOnly: 'all' },
    flowId: '',
  };

  const $ = (id) => document.getElementById(id);
  const svg = $('architecture-graph');
  const graphFrame = $('graph-frame');
  const detailPanel = $('detail-panel');
  const detailContent = $('detail-content');
  const searchInput = $('search');
  const searchResults = $('search-results');
  const sourceDialog = $('source-dialog');
  const flowPicker = $('flow-picker');
  let graphBounds = { x: 0, y: 0, width: 1000, height: 700 };
  let zoom = 1;
  let panX = 0;
  let panY = 0;
  let drag = null;
  let ignoreNextClick = false;
  let sourceCitation = null;
  let resultItems = [];
  let searchActiveIndex = -1;

  function element(tag, className, text) {
    const item = document.createElement(tag);
    if (className) item.className = className;
    if (text !== undefined) item.textContent = text;
    return item;
  }

  function svgElement(tag, attributes = {}) {
    const item = document.createElementNS(NS, tag);
    for (const [key, value] of Object.entries(attributes)) item.setAttribute(key, String(value));
    return item;
  }

  function addText(parent, text, className) {
    const item = svgElement('text', { class: className });
    item.textContent = text;
    parent.append(item);
    return item;
  }

  function citationsOf(facts) {
    const found = [];
    for (const fact of facts ?? []) {
      if (fact && typeof fact === 'object' && fact.cite) found.push(...[].concat(fact.cite));
    }
    return [...new Set(found)];
  }

  function citationButton(citationId) {
    const citation = model.citations[citationId];
    if (!citation) return null;
    const button = element('button', 'citation-link', citation.ref);
    button.type = 'button';
    button.title = `Open ${citation.ref}`;
    button.addEventListener('click', () => openSource(citationId));
    return button;
  }

  function addCitationButtons(parent, citationIds) {
    const ids = [...new Set(citationIds ?? [])];
    if (!ids.length) return;
    const row = element('div', 'fact-citations');
    for (const id of ids) {
      const button = citationButton(id);
      if (button) row.append(button);
    }
    if (row.childElementCount) parent.append(row);
  }

  function openSource(citationId) {
    const citation = model.citations[citationId];
    if (!citation) return;
    sourceCitation = citation;
    $('source-title').textContent = citation.ref;
    const code = $('source-code');
    code.replaceChildren();
    const lines = String(citation.code ?? '').split('\n');
    lines.forEach((line, index) => {
      const row = element('span', 'source-line');
      const number = element('span', 'line-number', String(citation.start + index));
      number.setAttribute('aria-hidden', 'true');
      const content = element('span', 'line-code', line);
      row.append(number, content);
      code.append(row);
    });
    if (!sourceDialog.open) sourceDialog.showModal();
  }

  function addFactList(parent, title, facts, options = {}) {
    const section = element('section', `detail-section${options.inferred ? ' inferred-section' : ''}`);
    const heading = element('h3', '', title);
    section.append(heading);
    const entries = Array.isArray(facts) ? facts : [];
    if (!entries.length) {
      section.append(element('p', options.emptyClass ?? '', options.emptyText ?? 'No details are recorded.'));
    } else {
      const list = element('ul');
      for (const fact of entries) {
        const row = element('li');
        if (typeof fact === 'string') {
          row.textContent = fact;
        } else {
          row.textContent = fact.text ?? fact.name ?? '';
          addCitationButtons(row, [].concat(fact.cite ?? []));
        }
        list.append(row);
      }
      section.append(list);
    }
    parent.append(section);
    return section;
  }

  function nodeFacts(node) {
    return Object.entries(node).filter(([, value]) => Array.isArray(value) &&
      value.some((entry) => entry && typeof entry === 'object' && ('text' in entry || 'name' in entry)));
  }

  function nodeCitationIds(node) {
    return [...new Set([
      ...citationsOf([node.summary]),
      ...nodeFacts(node).flatMap(([, facts]) => citationsOf(facts)),
    ])];
  }

  function addNodeMeta(container, node) {
    const meta = element('div', 'node-meta');
    const add = (text, className = '') => meta.append(element('span', `meta-chip ${className}`.trim(), text));
    add(model.kinds[node.kind] ? node.kind : 'component');
    add(model.boundaries[node.boundary] ?? node.boundary);
    for (const platform of node.platforms ?? []) add(platform);
    if (node.linuxOnly) add('Linux-only', 'linux');
    if (node.inferred?.length) add('Inferred', 'inferred');
    container.append(meta);
  }

  function renderNodeDetail(node) {
    $('detail-title').textContent = node.name;
    detailContent.replaceChildren();
    addNodeMeta(detailContent, node);
    if (node.summary?.text) {
      const summary = element('section', 'detail-section');
      summary.append(element('h3', '', 'Overview'));
      const paragraph = element('p', '', node.summary.text);
      addCitationButtons(paragraph, [].concat(node.summary.cite ?? []));
      summary.append(paragraph);
      detailContent.append(summary);
    }

    const responsibility = [...(node.responsibility ?? []), ...(node.scope ?? [])];
    addFactList(detailContent, 'Responsibility and scope', responsibility,
      { emptyText: 'No responsibility or scope details are recorded.' });
    const inputsOutputs = [];
    for (const [field, label] of [['inputs', 'Inputs'], ['outputs', 'Outputs']]) {
      if (node[field]?.length) inputsOutputs.push({ text: `${label}:` }, ...node[field]);
    }
    addFactList(detailContent, 'Inputs and outputs', inputsOutputs,
      { emptyText: 'No input or output details are recorded.' });
    const internals = [...(node.internals ?? []), ...(node.api ?? []), ...(node.state ?? [])];
    addFactList(detailContent, 'Internal components and behavior', internals,
      { emptyText: 'No internal component, API, or state details are recorded.' });
    addFactList(detailContent, 'Step-by-step flow', node.flow ?? [],
      { emptyText: 'No step-by-step flow is recorded.' });
    const dependencyFacts = [
      ...(node.dependencies ?? []),
      ...(node.libraries ?? []).map((name) => ({ text: `Library: ${name}` })),
    ];
    addFactList(detailContent, 'Dependencies and why', dependencyFacts,
      { emptyText: 'No dependencies are recorded.' });

    const citations = element('section', 'detail-section');
    citations.append(element('h3', '', `Code citations (${nodeCitationIds(node).length})`));
    addCitationButtons(citations, nodeCitationIds(node));
    if (!nodeCitationIds(node).length) citations.append(element('p', '', 'No code citations are recorded.'));
    detailContent.append(citations);

    addFactList(detailContent, 'Known failure modes', node.failures ?? [],
      { emptyText: 'No failure modes are recorded.' });
    addFactList(detailContent, 'Directly related tests', node.tests ?? [],
      { emptyText: 'No direct tests are recorded.', emptyClass: 'test-empty' });
    if (node.inferred?.length) {
      const inferred = element('section', 'detail-section inferred-section');
      inferred.append(element('h3', '', 'Inferred / ambiguous'));
      const list = element('ul');
      for (const item of node.inferred) {
        const row = element('li');
        row.append(element('span', 'inferred-marker', 'Inferred · '), document.createTextNode(item));
        list.append(row);
      }
      inferred.append(list);
      detailContent.append(inferred);
    } else {
      const inferred = element('section', 'detail-section inferred-section');
      inferred.append(element('h3', '', 'Inferred / ambiguous'), element('p', '', 'No inferred statements are recorded.'));
      detailContent.append(inferred);
    }
    addFactList(detailContent, 'Design rationale', node.rationale ?? [],
      { emptyText: 'No design rationale is recorded.' });

    const actions = element('section', 'detail-section');
    if (nav.hasChildren(model, node.id) &&
      !(state.level === 'module' && state.focusId === node.id)) {
      const moduleButton = element('button', 'quiet-button', 'Open module view');
      moduleButton.type = 'button';
      moduleButton.addEventListener('click', () => changeLevel('module', node.id));
      actions.append(moduleButton);
    }
    const implButton = element('button', 'quiet-button', 'Implementation view');
    implButton.type = 'button';
    implButton.addEventListener('click', () => changeLevel('implementation', node.id));
    actions.append(implButton);
    detailContent.append(actions);
    detailPanel.classList.add('open');
  }

  function relationFacts(edge) {
    const entries = [
      ['Data transferred', edge.data],
      ['Call direction', edge.direction],
      ['Protocol / API', edge.protocol],
      ['Trigger', edge.trigger],
      ['Failure / fallback', edge.failure],
    ];
    for (const [label, fact] of entries) {
      if (!fact) continue;
      const section = element('section', 'detail-section');
      section.append(element('h3', '', label));
      const paragraph = element('p', '', fact.text ?? '');
      addCitationButtons(paragraph, [].concat(fact.cite ?? []));
      section.append(paragraph);
      detailContent.append(section);
    }
    const tests = element('section', 'detail-section');
    tests.append(element('h3', '', 'Directly related tests'));
    if (edge.tests?.length) {
      addCitationButtons(tests, edge.tests);
    } else {
      tests.append(element('p', 'test-empty', 'No direct tests are recorded.'));
    }
    detailContent.append(tests);
    if (edge.inferred?.length) {
      const inferred = element('section', 'detail-section inferred-section');
      inferred.append(element('h3', '', 'Inferred / ambiguous'));
      const list = element('ul');
      edge.inferred.forEach((text) => list.append(element('li', '', `Inferred · ${text}`)));
      inferred.append(list);
      detailContent.append(inferred);
    }
  }

  function renderEdgeDetail(edge, groupEdges = [edge]) {
    $('detail-title').textContent = groupEdges.length > 1
      ? `${groupEdges.length} relationships` : edge.label;
    detailContent.replaceChildren();
    const key = element('div', 'relation-key');
    key.append(element('span', '', '● Incoming'), element('span', '', '● Outgoing'));
    key.children[0].style.color = 'var(--incoming)';
    key.children[1].style.color = 'var(--outgoing)';
    detailContent.append(key);
    if (groupEdges.length > 1) {
      const list = element('section', 'detail-section edge-list');
      list.append(element('h3', '', 'Relationships in this connection'));
      for (const item of groupEdges) {
        const button = element('button', `edge-item${item.id === state.selectedEdge ? ' active' : ''}`);
        button.type = 'button';
        const direction = nodeById.get(item.from)?.name + ' → ' + nodeById.get(item.to)?.name;
        button.append(element('strong', '', item.label), element('span', '', `${item.kind} · ${direction}`));
        button.addEventListener('click', () => selectEdge(item.id));
        list.append(button);
      }
      detailContent.append(list);
    }
    relationFacts(edge);
    detailPanel.classList.add('open');
  }

  function renderDetails() {
    const edge = state.selectedEdge ? edgeById.get(state.selectedEdge) : null;
    if (edge) {
      const group = nav.visibleEdges(model, state).find((item) => item.edges.some((entry) => entry.id === edge.id));
      renderEdgeDetail(edge, group?.edges ?? [edge]);
      return;
    }
    const node = state.selectedId ? nodeById.get(state.selectedId) : null;
    if (node) {
      renderNodeDetail(node);
      return;
    }
    $('detail-title').textContent = 'Select a component';
    detailContent.replaceChildren(element('p', 'empty-detail',
      'Choose a node or relationship in the map to inspect its behavior, dependencies, citations, and tests.'));
    detailPanel.classList.remove('open');
  }

  function addLegendItem(parent, swatch, text) {
    const row = element('div', 'legend-item');
    if (swatch) row.append(swatch);
    row.append(document.createTextNode(text));
    parent.append(row);
  }

  function renderLegend() {
    const root = $('legend-content');
    root.replaceChildren();
    const kinds = element('div', 'legend-block');
    kinds.append(element('span', 'legend-heading', 'Node kinds'));
    for (const [kind, description] of Object.entries(model.kinds)) {
      const swatch = element('span', 'legend-swatch');
      swatch.style.borderColor = nodeKindColor.get(kind);
      addLegendItem(kinds, swatch, kind);
    }
    root.append(kinds);

    const boundaries = element('div', 'legend-block');
    boundaries.append(element('span', 'legend-heading', 'Runtime boundaries'));
    for (const name of Object.keys(model.boundaries)) {
      const swatch = element('span', 'legend-swatch');
      swatch.style.borderColor = boundaryColor.get(name);
      addLegendItem(boundaries, swatch, name);
    }
    root.append(boundaries);

    const edgeKinds = element('div', 'legend-block');
    edgeKinds.append(element('span', 'legend-heading', 'Relationship kinds'));
    for (const [kind] of Object.entries(model.edgeKinds)) {
      const line = element('span', `legend-line${edgeKindIndex.get(kind) % 3 === 1 ? ' dashed' : edgeKindIndex.get(kind) % 3 === 2 ? ' dotted' : ''}`);
      line.style.borderColor = edgeKindColor.get(kind);
      addLegendItem(edgeKinds, line, kind);
    }
    root.append(edgeKinds);

    const markers = element('div', 'legend-block');
    markers.append(element('span', 'legend-heading', 'Selection & markers'));
    addLegendItem(markers, element('span', 'legend-dot'), 'Incoming relationship');
    addLegendItem(markers, element('span', 'legend-dot outgoing'), 'Outgoing relationship');
    addLegendItem(markers, element('span', 'marker-chip', 'Linux-only'), 'Runs only on Linux');
    addLegendItem(markers, element('span', 'marker-chip', 'Inferred'), 'Uncited interpretation');
    root.append(markers);
  }

  function nodePositioning(visibleNodes) {
    const positions = new Map();
    const containers = [];
    const visibleIds = new Set(visibleNodes.map((node) => node.id));

    function buildTree(id, forceExpand = false) {
      const children = visibleNodes.filter((node) => node.parent === id);
      const expanded = (forceExpand || state.expanded?.includes(id)) && children.length > 0;
      if (!expanded) {
        return {
          width: CARD_WIDTH + GROUP_PADDING * 2,
          height: CARD_HEIGHT + GROUP_PADDING * 2,
          nodes: new Map([[id, { x: GROUP_PADDING, y: GROUP_PADDING, ghost: false }]]),
          containers: [],
        };
      }

      const childTrees = children.map((child) => buildTree(child.id));
      const columnCount = Math.min(2, childTrees.length);
      const columnWidths = Array.from({ length: columnCount }, (_, column) =>
        Math.max(...childTrees.filter((_, index) => index % 2 === column).map((tree) => tree.width)));
      const rowCount = Math.ceil(childTrees.length / 2);
      const rowHeights = Array.from({ length: rowCount }, (_, row) =>
        Math.max(...childTrees.slice(row * 2, row * 2 + 2).map((tree) => tree.height)));
      const childGridWidth = columnWidths.reduce((sum, width) => sum + width, 0) +
        CARD_GAP_X * Math.max(0, columnCount - 1);
      const contentWidth = Math.max(CARD_WIDTH, childGridWidth);
      const width = contentWidth + GROUP_PADDING * 2;
      const nodeX = (width - CARD_WIDTH) / 2;
      const nodeY = GROUP_PADDING + 23;
      const childStartY = nodeY + CARD_HEIGHT + CARD_GAP_Y;
      const childGridHeight = rowHeights.reduce((sum, height) => sum + height, 0) +
        CARD_GAP_Y * Math.max(0, rowCount - 1);
      const height = childStartY + childGridHeight + GROUP_PADDING;
      const nodes = new Map([[id, { x: nodeX, y: nodeY, ghost: false }]]);
      const nestedContainers = [];
      const firstColumnX = (width - childGridWidth) / 2;
      const columnStarts = [firstColumnX];
      for (let column = 1; column < columnCount; column++) {
        columnStarts.push(columnStarts[column - 1] + columnWidths[column - 1] + CARD_GAP_X);
      }
      let rowY = childStartY;
      for (let row = 0; row < rowCount; row++) {
        for (let column = 0; column < 2; column++) {
          const index = row * 2 + column;
          if (index >= childTrees.length) continue;
          const tree = childTrees[index];
          const x = columnStarts[column] + (columnWidths[column] - tree.width) / 2;
          for (const [childId, point] of tree.nodes) {
            nodes.set(childId, { ...point, x: point.x + x, y: point.y + rowY });
          }
          for (const box of tree.containers) {
            nestedContainers.push({ ...box, x: box.x + x, y: box.y + rowY });
          }
        }
        rowY += rowHeights[row] + CARD_GAP_Y;
      }
      return {
        width,
        height,
        nodes,
        containers: [
          { nodeId: id, x: 0, y: 0, width, height },
          ...nestedContainers,
        ],
      };
    }

    if (state.level === 'module') {
      const focusId = state.focusId ?? state.selectedId;
      const tree = focusId ? buildTree(focusId, true) : null;
      if (tree) {
        for (const [id, point] of tree.nodes) positions.set(id, point);
        containers.push(...tree.containers);
      }
      const internals = new Set([focusId, ...nav.descendants(model, focusId)]);
      const ghosts = visibleNodes.filter((node) => !internals.has(node.id));
      const left = ghosts.filter((node) => model.edges.some((edge) =>
        internals.has(edge.to) && edge.from === node.id));
      const right = ghosts.filter((node) => !left.includes(node));
      const treeWidth = tree?.width ?? CARD_WIDTH + GROUP_PADDING * 2;
      const treeHeight = tree?.height ?? CARD_HEIGHT + GROUP_PADDING * 2;
      const ghostXLeft = -CARD_WIDTH - 36;
      const ghostXRight = treeWidth + 36;
      left.forEach((node, index) => positions.set(node.id, {
        x: ghostXLeft,
        y: (treeHeight - CARD_HEIGHT) / 2 + (index - (left.length - 1) / 2) * (CARD_HEIGHT + 22),
        ghost: true,
      }));
      right.forEach((node, index) => positions.set(node.id, {
        x: ghostXRight,
        y: (treeHeight - CARD_HEIGHT) / 2 + (index - (right.length - 1) / 2) * (CARD_HEIGHT + 22),
        ghost: true,
      }));
      positions.containers = containers;
      return positions;
    }

    const roots = model.nodes.filter((node) => node.parent === null && visibleIds.has(node.id))
      .sort((a, b) => (a.row ?? 0) - (b.row ?? 0) ||
        (a.col ?? 0) - (b.col ?? 0) || a.name.localeCompare(b.name));
    if (!roots.length) {
      positions.containers = containers;
      return positions;
    }
    const trees = new Map(roots.map((node) => [node.id, buildTree(node.id)]));
    const viewport = svg.getBoundingClientRect();
    const columnLimit = viewport.width <= 600
      ? Math.max(1, Math.floor(viewport.width / (CARD_WIDTH + CARD_GAP_X)))
      : Math.min(7, roots.length);
    let columnCount = 1;
    let bestScale = -1;
    for (let columns = 1; columns <= columnLimit; columns++) {
      const widths = Array.from({ length: columns }, (_, column) =>
        Math.max(...roots.filter((_, index) => index % columns === column)
          .map((node) => trees.get(node.id).width)));
      const rows = Math.ceil(roots.length / columns);
      const heights = Array.from({ length: rows }, (_, row) =>
        Math.max(...roots.slice(row * columns, row * columns + columns)
          .map((node) => trees.get(node.id).height)));
      const width = widths.reduce((sum, item) => sum + item, 0) + 22 * Math.max(0, columns - 1);
      const height = heights.reduce((sum, item) => sum + item, 0) + 28 * Math.max(0, rows - 1);
      const scale = Math.min(viewport.width / Math.max(1, width), viewport.height / Math.max(1, height));
      if (scale > bestScale) {
        bestScale = scale;
        columnCount = columns;
      }
    }
    const rowCount = Math.ceil(roots.length / columnCount);
    const columnWidths = Array.from({ length: columnCount }, (_, column) =>
      Math.max(...roots.filter((_, index) => index % columnCount === column)
        .map((node) => trees.get(node.id).width)));
    const rowHeights = Array.from({ length: rowCount }, (_, row) =>
      Math.max(...roots.slice(row * columnCount, row * columnCount + columnCount)
        .map((node) => trees.get(node.id).height)));
    const columnX = [];
    let x = 0;
    for (const width of columnWidths) {
      columnX.push(x);
      x += width + 22;
    }
    const rowY = [];
    let y = 0;
    for (const height of rowHeights) {
      rowY.push(y);
      y += height + 28;
    }
    roots.forEach((root, index) => {
      const tree = trees.get(root.id);
      const column = index % columnCount;
      const row = Math.floor(index / columnCount);
      const originX = columnX[column] + (columnWidths[column] - tree.width) / 2;
      const originY = rowY[row];
      for (const [id, point] of tree.nodes) {
        if (visibleIds.has(id)) positions.set(id, { ...point, x: point.x + originX, y: point.y + originY });
      }
      for (const box of tree.containers) {
        containers.push({
          ...box,
          x: box.x + originX,
          y: box.y + originY,
        });
      }
    });
    positions.containers = containers;
    return positions;
  }

  function graphEdgesFor(visibleNodes) {
    if (state.level === 'module') return nav.visibleEdges(model, state);
    return nav.visibleEdges(model, state);
  }

  function setGraphTransform() {
    const world = svg.querySelector('.graph-world');
    if (world) world.setAttribute('transform', `translate(${panX} ${panY}) scale(${zoom})`);
  }

  function fitGraph(fullMap = false, forceDense = false) {
    const boxes = [];
    svg.querySelectorAll('.node-group').forEach((group) => {
      const x = Number(group.dataset.x), y = Number(group.dataset.y);
      boxes.push({ x, y, right: x + CARD_WIDTH, bottom: y + CARD_HEIGHT });
    });
    svg.querySelectorAll('.graph-container').forEach((group) => {
      const box = group.dataset.bounds.split(',').map(Number);
      boxes.push({ x: box[0], y: box[1], right: box[0] + box[2], bottom: box[1] + box[3] });
    });
    svg.querySelectorAll('.link-visible').forEach((path) => {
      const box = path.getBBox();
      boxes.push({ x: box.x, y: box.y, right: box.x + box.width, bottom: box.y + box.height });
    });
    svg.querySelectorAll('.edge-count-bg, .edge-label-overlay.selected .edge-label-bg, .edge-label-overlay.revealed .edge-label-bg').forEach((element) => {
      const box = element.getBBox();
      boxes.push({ x: box.x, y: box.y, right: box.x + box.width, bottom: box.y + box.height });
    });
    if (!boxes.length) return;
    const padding = 20;
    let minX = Math.min(...boxes.map((box) => box.x)) - padding;
    let minY = Math.min(...boxes.map((box) => box.y)) - padding;
    let maxX = Math.max(...boxes.map((box) => box.right)) + padding;
    let maxY = Math.max(...boxes.map((box) => box.bottom)) + padding;
    let width = maxX - minX;
    let height = maxY - minY;
    const rect = svg.getBoundingClientRect();
    if (rect.width <= 600 && !fullMap) {
      width = Math.max(rect.width, CARD_WIDTH * 2 + 35);
      height = Math.max(rect.height, CARD_HEIGHT * 3 + 50);
      const focus = state.focusId && [...svg.querySelectorAll('.node-group')]
        .find((group) => group.dataset.id === state.focusId);
      if (focus) {
        const fx = Number(focus.dataset.x), fy = Number(focus.dataset.y);
        minX = fx + CARD_WIDTH / 2 - width / 2;
        minY = Math.max(minY, fy - 16);
      } else {
        minX = Math.max(minX, 0);
      }
    } else {
      const aspect = rect.width / Math.max(1, rect.height);
      if (width / height < aspect) {
        const expandedWidth = height * aspect;
        minX -= (expandedWidth - width) / 2;
        width = expandedWidth;
      } else {
        const expandedHeight = width / aspect;
        minY -= (expandedHeight - height) / 2;
        height = expandedHeight;
      }
      const currentViewBox = svg.getAttribute('viewBox');
      const candidateScale = Math.min(rect.width / width, rect.height / height);
      if (!forceDense && !fullMap && rect.width < 900 && currentViewBox && candidateScale < .64) {
        const previous = currentViewBox.split(/\s+/).map(Number);
        const viewWidth = previous[2] || width;
        const viewHeight = previous[3] || height;
        const nodeGroups = [...svg.querySelectorAll('.node-group')];
        const nodeOrigins = nodeGroups.map((group) => ({
          x: Number(group.dataset.x),
          y: Number(group.dataset.y),
        }));
        const expandedRoot = model.nodes
          .filter((node) => node.parent === null && state.expanded?.includes(node.id) &&
            model.nodes.some((child) => child.parent === node.id))
          .sort((a, b) => (a.row ?? 0) - (b.row ?? 0) || (a.col ?? 0) - (b.col ?? 0))[0];
        const focusId = state.selectedId ?? state.focusId ?? expandedRoot?.id;
        const focused = focusId && nodeGroups.find((group) => group.dataset.id === focusId);
        const anchorX = focused
          ? Number(focused.dataset.x) + CARD_WIDTH / 2 - viewWidth / 2
          : Math.min(...nodeOrigins.map((point) => point.x)) - padding;
        const anchorY = focused
          ? Number(focused.dataset.y) - padding
          : Math.min(...nodeOrigins.map((point) => point.y)) - padding;
        graphBounds = { x: anchorX, y: anchorY, width: viewWidth, height: viewHeight };
        svg.setAttribute('viewBox', `${anchorX} ${anchorY} ${viewWidth} ${viewHeight}`);
        zoom = 1;
        panX = 0;
        panY = 0;
        setGraphTransform();
        return;
      }
    }
    graphBounds = { x: minX, y: minY, width, height };
    svg.setAttribute('viewBox', `${minX} ${minY} ${width} ${height}`);
    zoom = 1;
    panX = 0;
    panY = 0;
    setGraphTransform();
  }

  function drawNode(node, point, layer, positions) {
    const width = CARD_WIDTH, height = CARD_HEIGHT;
    const edge = state.selectedEdge ? edgeById.get(state.selectedEdge) : null;
    const isEndpoint = edge && [
      nearestVisibleForEdge(edge.from, positions),
      nearestVisibleForEdge(edge.to, positions),
    ].includes(node.id);
    const group = svgElement('g', {
      class: `node-group${point.ghost ? ' ghost' : ''}${node.id === state.selectedId ? ' selected' : ''}${isEndpoint ? ' edge-endpoint' : ''}`,
      tabindex: '0',
      role: 'button',
      'aria-label': `${node.name}, ${node.kind}, ${model.boundaries[node.boundary] ?? node.boundary}${node.linuxOnly ? ', Linux-only' : ''}. Press Enter to select.`,
      'data-id': node.id,
      'data-x': point.x,
      'data-y': point.y,
    });
    group.style.setProperty('--node-color', nodeKindColor.get(node.kind) ?? palette[0]);
    group.style.setProperty('--boundary-color', boundaryColor.get(node.boundary) ?? palette[1]);
    group.setAttribute('transform', `translate(${point.x} ${point.y})`);
    const title = svgElement('title');
    title.textContent = `${node.name} — ${model.kinds[node.kind] ?? node.kind}; ${model.boundaries[node.boundary] ?? node.boundary}${node.summary?.text ? `; ${node.summary.text}` : ''}`;
    group.append(title);
    group.append(svgElement('rect', { class: 'node-card', width, height, rx: 12 }));
    group.append(svgElement('rect', { class: 'node-boundary-band', x: 0, y: 0, width, height: 8, rx: 8 }));

    const titleLines = wrapText(node.name, 18, 2);
    const titleNodes = [];
    titleLines.forEach((line, index) => {
      const text = addText(group, line, 'node-title');
      text.setAttribute('x', '14');
      text.setAttribute('y', String(29 + index * 18));
      titleNodes.push(text);
    });
    const tagY = titleLines.length > 1 ? 66 : 53;
    const descriptor = addText(group, `${node.kind} · ${node.boundary}`, 'node-subtitle');
    descriptor.setAttribute('x', '14');
    descriptor.setAttribute('y', String(tagY));
    let chipX = 14;
    const markers = [];
    if (node.linuxOnly) markers.push('Linux-only');
    if (point.ghost) markers.push('External neighbor');
    if (node.inferred?.length) markers.push('Inferred');
    markers.forEach((marker) => {
      const label = addText(group, marker, marker === 'Inferred' || marker === 'Linux-only' ? 'node-marker' : 'node-subtitle');
      label.setAttribute('x', String(chipX));
      label.setAttribute('y', '81');
      chipX += marker.length * 6 + 17;
    });
    if (nav.hasChildren(model, node.id) && state.level !== 'module') {
      const expanded = state.expanded?.includes(node.id);
      const toggle = svgElement('g', {
        role: 'button',
        tabindex: '0',
        'aria-label': `${expanded ? 'Collapse' : 'Expand'} ${node.name}`,
        class: 'expand-control',
      });
      toggle.append(svgElement('circle', { class: 'expand-circle', cx: width - 18, cy: 18, r: 11 }));
      const glyph = addText(toggle, expanded ? '−' : '+', 'expand-glyph');
      glyph.setAttribute('x', String(width - 18));
      glyph.setAttribute('y', '18');
      toggle.addEventListener('click', (event) => {
        event.stopPropagation();
        toggleNode(node.id);
      });
      toggle.addEventListener('keydown', (event) => {
        if (event.key === 'Enter' || event.key === ' ') {
          event.preventDefault();
          event.stopPropagation();
          toggleNode(node.id);
        }
      });
      group.append(toggle);
    }
    group.addEventListener('click', () => {
      if (ignoreNextClick) return;
      selectNode(node.id);
    });
    group.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        selectNode(node.id);
      } else if (['ArrowRight', 'ArrowDown', 'ArrowLeft', 'ArrowUp'].includes(event.key)) {
        event.preventDefault();
        focusNeighbor(node.id, event.key);
      }
    });
    layer.append(group);
    const titleWidth = width - 14 - (nav.hasChildren(model, node.id) ? 42 : 14);
    titleNodes.forEach((text) => {
      if (text.getComputedTextLength() > titleWidth) {
        text.setAttribute('textLength', String(titleWidth));
        text.setAttribute('lengthAdjust', 'spacingAndGlyphs');
      }
    });
  }

  function drawContainers(containers, layer) {
    const ordered = [...containers].sort((a, b) => b.width * b.height - a.width * a.height);
    for (const box of ordered) {
      const node = nodeById.get(box.nodeId);
      if (!node) continue;
      const group = svgElement('g', {
        class: 'graph-container',
        'data-bounds': `${box.x},${box.y},${box.width},${box.height}`,
        'aria-label': `${node.name} module boundary`,
      });
      group.style.setProperty('--boundary-color', boundaryColor.get(node.boundary) ?? palette[1]);
      group.append(svgElement('rect', {
        class: 'container-box', x: box.x, y: box.y, width: box.width, height: box.height,
        rx: 15,
      }));
      const label = svgElement('text', { class: 'container-label', x: box.x + 12, y: box.y + 17 });
      label.textContent = `${node.name} · ${node.boundary}`;
      group.append(label);
      layer.append(group);
    }
  }

  function wrapText(value, maxLength, maxLines) {
    const words = String(value).split(/\s+/).filter(Boolean);
    const lines = [];
    let current = '';
    for (const word of words) {
      const next = current ? `${current} ${word}` : word;
      if (next.length > maxLength && current) {
        lines.push(current);
        current = word;
      } else current = next;
      if (lines.length === maxLines) break;
    }
    if (current && lines.length < maxLines) lines.push(current);
    if (lines.length === maxLines && words.join(' ').length > lines.join(' ').length) {
      lines[maxLines - 1] = `${lines[maxLines - 1].slice(0, Math.max(0, maxLength - 1))}…`;
    }
    return lines;
  }

  function linePath(fromId, toId, positions) {
    const from = positions.get(fromId);
    const to = positions.get(toId);
    const sourceCenter = { x: from.x + CARD_WIDTH / 2, y: from.y + CARD_HEIGHT / 2 };
    const targetCenter = { x: to.x + CARD_WIDTH / 2, y: to.y + CARD_HEIGHT / 2 };
    const start = nav.cardBorderPoint(sourceCenter, targetCenter, CARD_WIDTH, CARD_HEIGHT);
    const end = nav.cardBorderPoint(targetCenter, sourceCenter, CARD_WIDTH, CARD_HEIGHT);
    const obstacles = [...positions.entries()]
      .filter(([id]) => id !== fromId && id !== toId)
      .map(([, point]) => ({
        left: point.x - 12,
        top: point.y - 12,
        right: point.x + CARD_WIDTH + 12,
        bottom: point.y + CARD_HEIGHT + 12,
      }));
    const allX = [start.x, end.x, ...obstacles.flatMap((box) => [box.left, box.right])];
    const allY = [start.y, end.y, ...obstacles.flatMap((box) => [box.top, box.bottom])];
    const lowX = Math.min(...allX) - 24, highX = Math.max(...allX) + 24;
    const lowY = Math.min(...allY) - 24, highY = Math.max(...allY) + 24;
    const xs = [...new Set([...allX, lowX, highX])].sort((a, b) => a - b);
    const ys = [...new Set([...allY, lowY, highY])].sort((a, b) => a - b);
    const nx = xs.length, ny = ys.length;
    const validPoint = (x, y) => !obstacles.some((box) =>
      x > box.left && x < box.right && y > box.top && y < box.bottom);
    const clearSegment = (a, b) => {
      if (Math.abs(a.y - b.y) < .01) {
        return !obstacles.some((box) => a.y > box.top && a.y < box.bottom &&
          Math.max(Math.min(a.x, b.x), box.left) < Math.min(Math.max(a.x, b.x), box.right));
      }
      return !obstacles.some((box) => a.x > box.left && a.x < box.right &&
        Math.max(Math.min(a.y, b.y), box.top) < Math.min(Math.max(a.y, b.y), box.bottom));
    };
    const startX = xs.indexOf(start.x), startY = ys.indexOf(start.y);
    const endX = xs.indexOf(end.x), endY = ys.indexOf(end.y);
    const startGrid = startY * nx + startX;
    const endGrid = endY * nx + endX;
    const stateCount = nx * ny * 3;
    const costs = new Float64Array(stateCount).fill(Infinity);
    const previous = new Int32Array(stateCount).fill(-1);
    const heap = [];
    const push = (item) => {
      heap.push(item);
      let index = heap.length - 1;
      while (index) {
        const parent = (index - 1) >> 1;
        if (heap[parent].priority <= item.priority) break;
        heap[index] = heap[parent];
        index = parent;
      }
      heap[index] = item;
    };
    const pop = () => {
      const first = heap[0];
      const last = heap.pop();
      if (heap.length) {
        let index = 0;
        while (true) {
          const left = index * 2 + 1, right = left + 1;
          if (left >= heap.length) break;
          const child = right < heap.length && heap[right].priority < heap[left].priority ? right : left;
          if (heap[child].priority >= last.priority) break;
          heap[index] = heap[child];
          index = child;
        }
        heap[index] = last;
      }
      return first;
    };
    const heuristic = (grid) => {
      const x = grid % nx, y = Math.floor(grid / nx);
      return Math.abs(xs[x] - end.x) + Math.abs(ys[y] - end.y);
    };
    const startState = startGrid * 3 + 2;
    costs[startState] = 0;
    push({ state: startState, priority: heuristic(startGrid) });
    let finish = -1;
    const moves = [[1, 0, 0], [-1, 0, 0], [0, 1, 1], [0, -1, 1]];
    while (heap.length) {
      const current = pop();
      if (current.priority < 0) break;
      const grid = Math.floor(current.state / 3);
      const direction = current.state % 3;
      const cost = costs[current.state];
      if (grid === endGrid) {
        finish = current.state;
        break;
      }
      const ix = grid % nx, iy = Math.floor(grid / nx);
      const point = { x: xs[ix], y: ys[iy] };
      for (const [dx, dy, nextDirection] of moves) {
        const x = ix + dx, y = iy + dy;
        if (x < 0 || x >= nx || y < 0 || y >= ny) continue;
        const nextPoint = { x: xs[x], y: ys[y] };
        if (!validPoint(nextPoint.x, nextPoint.y) || !clearSegment(point, nextPoint)) continue;
        const nextGrid = y * nx + x;
        const nextState = nextGrid * 3 + nextDirection;
        const distance = Math.abs(nextPoint.x - point.x) + Math.abs(nextPoint.y - point.y);
        const nextCost = cost + distance + (direction !== 2 && direction !== nextDirection ? 40 : 0);
        if (nextCost >= costs[nextState]) continue;
        costs[nextState] = nextCost;
        previous[nextState] = current.state;
        push({ state: nextState, priority: nextCost + heuristic(nextGrid) });
      }
    }

    let points = [start, end];
    if (finish >= 0) {
      const reversed = [];
      for (let cursor = finish; cursor >= 0; cursor = previous[cursor]) {
        const grid = Math.floor(cursor / 3);
        reversed.push({ x: xs[grid % nx], y: ys[Math.floor(grid / nx)] });
        if (cursor === startState) break;
      }
      points = reversed.reverse();
      points = points.filter((point, index) => {
        if (index === 0 || index === reversed.length - 1) return true;
        const before = points[index - 1], after = reversed[index + 1];
        return !((before.x === point.x && point.x === after.x) ||
          (before.y === point.y && point.y === after.y));
      });
    }
    const commands = [`M ${points[0].x} ${points[0].y}`];
    for (let index = 1; index < points.length - 1; index++) {
      const previousPoint = points[index - 1], corner = points[index], nextPoint = points[index + 1];
      const beforeLength = Math.hypot(corner.x - previousPoint.x, corner.y - previousPoint.y);
      const afterLength = Math.hypot(nextPoint.x - corner.x, nextPoint.y - corner.y);
      const radius = Math.min(12, beforeLength / 2, afterLength / 2);
      const before = {
        x: corner.x + (previousPoint.x - corner.x) / Math.max(beforeLength, 1) * radius,
        y: corner.y + (previousPoint.y - corner.y) / Math.max(beforeLength, 1) * radius,
      };
      const after = {
        x: corner.x + (nextPoint.x - corner.x) / Math.max(afterLength, 1) * radius,
        y: corner.y + (nextPoint.y - corner.y) / Math.max(afterLength, 1) * radius,
      };
      commands.push(`L ${before.x} ${before.y} Q ${corner.x} ${corner.y} ${after.x} ${after.y}`);
    }
    const last = points.at(-1);
    commands.push(`L ${last.x} ${last.y}`);
    let remaining = 0;
    const lengths = points.slice(1).map((point, index) =>
      Math.hypot(point.x - points[index].x, point.y - points[index].y));
    const total = lengths.reduce((sum, length) => sum + length, 0);
    for (let index = 0; index < lengths.length; index++) {
      if (remaining + lengths[index] >= total / 2) {
        const fraction = (total / 2 - remaining) / lengths[index];
        const dx = points[index + 1].x - points[index].x;
        const dy = points[index + 1].y - points[index].y;
        const segmentLength = Math.max(lengths[index], 1);
        return {
          d: commands.join(' '),
          cx: points[index].x + (points[index + 1].x - points[index].x) * fraction,
          cy: points[index].y + (points[index + 1].y - points[index].y) * fraction,
          nx: -dy / segmentLength,
          ny: dx / segmentLength,
        };
      }
      remaining += lengths[index];
    }
    return {
      d: commands.join(' '), cx: (start.x + end.x) / 2, cy: (start.y + end.y) / 2, nx: 0, ny: -1,
    };
  }

  function relationState(edges) {
    if (!state.selectedId) {
      return state.selectedEdge
        ? edges.some((edge) => edge.id === state.selectedEdge) ? 'selected' : 'unrelated'
        : 'normal';
    }
    const kinds = new Set(edges.map((edge) => nav.relationClass(model, edge, state.selectedId)));
    if (kinds.has('unrelated') && kinds.size === 1) return 'unrelated';
    if (kinds.has('incoming') && kinds.has('outgoing')) return 'mixed';
    if (kinds.has('incoming')) return 'incoming';
    if (kinds.has('outgoing')) return 'outgoing';
    if (kinds.has('internal')) return 'internal';
    return 'unrelated';
  }

  function positionEdgeLabel(textNode, background, path, positions, occupied) {
    let bounds = textNode.getBBox();
    if (bounds.width > 280) {
      textNode.setAttribute('textLength', '280');
      textNode.setAttribute('lengthAdjust', 'spacingAndGlyphs');
      bounds = textNode.getBBox();
    }
    let best = null;
    for (const offset of [0, 20, -20, 38, -38, 58, -58, 82, -82, 110, -110, 142, -142]) {
      const x = path.cx + path.nx * offset;
      const y = path.cy + path.ny * offset - 5;
      textNode.setAttribute('x', String(x));
      textNode.setAttribute('y', String(y));
      const textBounds = textNode.getBBox();
      const box = {
        x: textBounds.x - 6,
        y: textBounds.y - 4,
        width: textBounds.width + 12,
        height: textBounds.height + 8,
      };
      const hitsNode = [...positions.values()].some((point) =>
        box.x < point.x + CARD_WIDTH && box.x + box.width > point.x &&
        box.y < point.y + CARD_HEIGHT && box.y + box.height > point.y);
      const hitsLabel = occupied.some((other) =>
        box.x < other.x + other.width && box.x + box.width > other.x &&
        box.y < other.y + other.height && box.y + box.height > other.y);
      const points = [...positions.values()];
      const insideMap = box.x >= Math.min(...points.map((point) => point.x)) - 12 &&
        box.y >= Math.min(...points.map((point) => point.y)) - 12 &&
        box.x + box.width <= Math.max(...points.map((point) => point.x + CARD_WIDTH)) + 12 &&
        box.y + box.height <= Math.max(...points.map((point) => point.y + CARD_HEIGHT)) + 12;
      const score = (hitsNode ? 100000 : 0) + (hitsLabel ? 10000 : 0) +
        (!insideMap ? 1000 : 0) + Math.abs(offset);
      if (!best || score < best.score) best = { score, box, x, y };
      if (!hitsNode && !hitsLabel && insideMap) break;
    }
    textNode.setAttribute('x', String(best.x));
    textNode.setAttribute('y', String(best.y));
    background.setAttribute('x', String(best.box.x));
    background.setAttribute('y', String(best.box.y));
    background.setAttribute('width', String(best.box.width));
    background.setAttribute('height', String(best.box.height));
    occupied.push(best.box);
  }

  function drawEdge(group, positions, layer, labelLayer, occupiedLabels, index, markerDefs) {
    const from = positions.get(group.from);
    const to = positions.get(group.to);
    if (!from || !to) return;
    const first = group.edges[0];
    const color = edgeKindColor.get(first.kind) ?? palette[0];
    const kindIndex = edgeKindIndex.get(first.kind) ?? 0;
    const selected = group.edges.some((edge) => edge.id === state.selectedEdge);
    const classification = relationState(group.edges);
    const edgeGroup = svgElement('g', {
      class: `edge-group ${classification}${selected ? ' selected' : ''}`,
      tabindex: '0',
      role: 'button',
      'aria-label': `${group.edges.length} relationship${group.edges.length === 1 ? '' : 's'} between ${nodeById.get(group.from)?.name} and ${nodeById.get(group.to)?.name}: ${group.edges.map((edge) => edge.label).join('; ')}. Press Enter for details.`,
      'data-from': group.from,
      'data-to': group.to,
      'data-edge-ids': group.edges.map((edge) => edge.id).join(','),
    });
    const path = linePath(group.from, group.to, positions);
    const markerId = `arrow-${kindIndex}`;
    if (!markerDefs.querySelector(`#${markerId}`)) {
      const marker = svgElement('marker', {
        id: markerId, markerWidth: 8, markerHeight: 8, refX: 6, refY: 3,
        orient: 'auto-start-reverse', markerUnits: 'strokeWidth',
      });
      marker.append(svgElement('path', { d: 'M 0 0 L 6 3 L 0 6 z', fill: color }));
      markerDefs.append(marker);
    }
    const visiblePath = svgElement('path', {
      class: 'link-visible',
      d: path.d,
      stroke: color,
      'stroke-width': classification === 'unrelated' ? 1.8 : 2.6,
      'stroke-dasharray': kindIndex % 3 === 1 ? '7 5' : kindIndex % 3 === 2 ? '2 5' : '',
      'marker-end': `url(#${markerId})`,
    });
    const reversed = group.edges.some((edge) =>
      nearestVisibleForEdge(edge.from, positions) === group.to &&
      nearestVisibleForEdge(edge.to, positions) === group.from);
    if (reversed) visiblePath.setAttribute('marker-start', `url(#${markerId})`);
    edgeGroup.append(visiblePath);
    edgeGroup.append(svgElement('path', { class: 'link-hit', d: path.d }));

    const title = svgElement('title');
    title.textContent = group.edges.map((edge) => `${edge.kind}: ${edge.label}`).join(' · ');
    edgeGroup.append(title);
    edgeGroup.addEventListener('click', () => {
      if (ignoreNextClick) return;
      selectEdge(first.id);
    });
    edgeGroup.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        selectEdge(first.id);
      }
    });
    layer.append(edgeGroup);

    if (group.edges.length > 1) {
      const count = svgElement('g', { class: `edge-count-overlay${classification === 'unrelated' ? ' unrelated' : ''}` });
      count.append(svgElement('circle', {
        class: 'edge-count-bg', cx: path.cx, cy: path.cy, r: 10,
        stroke: color, 'stroke-width': 1.5,
      }));
      const countText = addText(count, String(group.edges.length), 'edge-count');
      countText.setAttribute('x', String(path.cx));
      countText.setAttribute('y', String(path.cy));
      labelLayer.append(count);
    }

    const labelGroup = svgElement('g', {
      class: `edge-label-overlay${classification === 'unrelated' ? ' unrelated' : ''}${selected ? ' selected' : ''}`,
    });
    const background = svgElement('rect', { class: 'edge-label-bg', rx: 4 });
    const label = svgElement('text', { class: 'edge-label', 'text-anchor': 'middle' });
    let labelText = group.edges.length > 1
      ? `${first.label} · ${group.edges.length}` : first.label;
    if (labelText.length > 44) labelText = `${labelText.slice(0, 41)}…`;
    label.textContent = labelText;
    labelGroup.append(background, label);
    labelLayer.append(labelGroup);
    positionEdgeLabel(label, background, path, positions, occupiedLabels);
    const reveal = () => labelGroup.classList.add('revealed');
    const conceal = () => {
      if (!selected) labelGroup.classList.remove('revealed');
    };
    edgeGroup.addEventListener('pointerenter', reveal);
    edgeGroup.addEventListener('pointerleave', conceal);
    edgeGroup.addEventListener('focusin', reveal);
    edgeGroup.addEventListener('focusout', conceal);
  }

  function nearestVisibleForEdge(id, positions) {
    let node = nodeById.get(id);
    while (node) {
      if (positions.has(node.id)) return node.id;
      node = node.parent ? nodeById.get(node.parent) : null;
    }
    return null;
  }

  function renderGraph(fit = false, forceDense = false) {
    const isImplementation = state.level === 'implementation';
    graphFrame.hidden = isImplementation;
    $('filters-panel').hidden = isImplementation;
    document.querySelector('.tool-panels').hidden = isImplementation;
    $('hidden-count').hidden = isImplementation;
    document.querySelector('.graph-controls').hidden = isImplementation;
    $('expand-all').hidden = state.level !== 'overview';
    $('collapse-all').hidden = state.level !== 'overview';
    if (isImplementation) return;
    const visible = nav.visibleNodes(model, state);
    $('empty-state').hidden = visible.length > 0;
    const positions = nodePositioning(visible);
    const defs = svgElement('defs');
    const containerLayer = svgElement('g', { class: 'graph-containers' });
    const edgeLayer = svgElement('g', { class: 'graph-edges' });
    const nodeLayer = svgElement('g', { class: 'graph-nodes' });
    const edgeLabelLayer = svgElement('g', { class: 'edge-label-layer' });
    const world = svgElement('g', { class: 'graph-world' });
    world.append(containerLayer, edgeLayer, nodeLayer, edgeLabelLayer);
    svg.replaceChildren(defs, world);
    drawContainers(positions.containers ?? [], containerLayer);
    const groups = graphEdgesFor(visible).filter((group) =>
      positions.has(group.from) && positions.has(group.to));
    const occupiedLabels = [];
    groups.forEach((group, index) =>
      drawEdge(group, positions, edgeLayer, edgeLabelLayer, occupiedLabels, index, defs));
    visible.forEach((node) => {
      const point = positions.get(node.id);
      if (point) drawNode(node, point, nodeLayer, positions);
    });
    if (fit) fitGraph(false, forceDense);
    else setGraphTransform();
    const hidden = nav.hiddenCount(model, state);
    $('hidden-count').textContent = `${hidden} hidden of ${model.nodes.length}`;
    $('filter-summary').textContent = (state.filters.crate || state.filters.platform ||
      state.filters.boundary || state.filters.linuxOnly !== 'all') ? 'active' : '';
  }

  function selectNode(id) {
    Object.assign(state, nav.selectNode(state, id));
    render();
    updateHash(true);
  }

  function selectEdge(id) {
    Object.assign(state, nav.selectEdge(state, id));
    render();
    updateHash(true);
  }

  function changeLevel(level, id) {
    Object.assign(state, nav.navigateTo(state, level, id, id));
    if (level !== 'overview') state.expanded = nav.expandAncestors(model, state, id);
    if (level === 'overview') state.expanded = state.expanded ?? [];
    state.flowId = '';
    flowPicker.value = '';
    render(true, true);
    updateHash(true);
  }

  function clearSelection() {
    Object.assign(state, nav.closeSelection(state));
    render();
    updateHash(true);
  }

  function navigateBreadcrumb(crumb) {
    if (crumb.level === 'overview') {
      state.level = 'overview';
      state.focusId = null;
      state.selectedId = null;
      state.selectedEdge = null;
    } else if (crumb.label === 'Implementation') {
      state.level = 'implementation';
      state.focusId = crumb.id;
      state.selectedId = crumb.id;
      state.selectedEdge = null;
    } else {
      state.level = 'module';
      state.focusId = crumb.id;
      state.selectedId = crumb.id;
      state.selectedEdge = null;
    }
    render(true, true);
    updateHash(true);
  }

  function toggleNode(id) {
    const expanded = new Set(state.expanded ?? []);
    if (expanded.has(id)) {
      expanded.delete(id);
      nav.descendants(model, id).forEach((child) => expanded.delete(child));
    } else expanded.add(id);
    state.expanded = [...expanded];
    render(true);
    updateHash(true);
  }

  function updateHash(push) {
    const hash = nav.serializeHash(state);
    if (hash === location.hash) return;
    if (push) history.pushState({}, '', hash);
    else history.replaceState({}, '', hash);
  }

  function renderBreadcrumbs() {
    const root = $('breadcrumbs');
    root.replaceChildren();
    nav.breadcrumbs(model, state).forEach((crumb, index, crumbs) => {
      if (index) root.append(element('span', 'crumb-separator', '›'));
      const isCurrent = index === crumbs.length - 1;
      const button = element('button', `crumb${isCurrent ? ' current' : ''}`, crumb.label);
      button.type = 'button';
      button.setAttribute('aria-current', isCurrent ? 'page' : 'false');
      button.addEventListener('click', () => navigateBreadcrumb(crumb));
      root.append(button);
    });
  }

  function populateSelect(select, values, firstLabel) {
    select.replaceChildren();
    const first = element('option', '', firstLabel);
    first.value = '';
    select.append(first);
    for (const value of values) {
      const option = element('option', '', value);
      option.value = value;
      select.append(option);
    }
  }

  function initializeFilters() {
    const crates = [...new Set(model.nodes.map((node) => node.crate).filter(Boolean))].sort();
    const platforms = [...new Set(model.nodes.flatMap((node) => node.platforms ?? []))].sort();
    populateSelect($('crate-filter'), crates, 'All crates');
    populateSelect($('platform-filter'), platforms, 'All platforms');
    populateSelect($('boundary-filter'), Object.keys(model.boundaries), 'All boundaries');
    const bindings = [
      ['crate-filter', 'crate'],
      ['platform-filter', 'platform'],
      ['boundary-filter', 'boundary'],
      ['linux-filter', 'linuxOnly'],
    ];
    bindings.forEach(([elementId, field]) => {
      $(elementId).value = state.filters[field];
      $(elementId).addEventListener('change', () => {
        state.filters[field] = $(elementId).value;
        renderGraph(true);
        renderDetails();
      });
    });
  }

  function renderSearch(query) {
    const hits = nav.search(model, query);
    resultItems = hits;
    searchActiveIndex = -1;
    searchResults.replaceChildren();
    if (!query.trim()) {
      searchResults.hidden = true;
      return;
    }
    searchResults.hidden = false;
    if (!hits.length) {
      searchResults.append(element('div', 'no-results', 'No matching modules, files, functions, or libraries.'));
      return;
    }
    const groups = new Map();
    hits.forEach((hit, index) => {
      if (!groups.has(hit.type)) groups.set(hit.type, []);
      groups.get(hit.type).push({ hit, index });
    });
    for (const [type, results] of groups) {
      searchResults.append(element('div', 'search-group-title', type));
      for (const { hit, index } of results.slice(0, 8)) {
        const button = element('button', 'search-result');
        button.type = 'button';
        button.setAttribute('role', 'option');
        button.dataset.resultIndex = String(index);
        button.append(element('strong', '', hit.label));
        const owner = nodeById.get(hit.nodeId)?.name ?? hit.nodeId;
        button.append(element('small', '', `${owner}${hit.sublabel ? ` · ${hit.sublabel}` : ''}`));
        button.addEventListener('click', () => chooseSearchResult(hit));
        searchResults.append(button);
      }
    }
  }

  function chooseSearchResult(result) {
    const selected = nav.selectSearchResult(model, state, result);
    Object.assign(state, selected.state);
    state.selectedEdge = null;
    state.expanded = selected.state.expanded;
    state.flowId = '';
    flowPicker.value = '';
    applyFiltersToForm();
    searchResults.hidden = true;
    searchInput.value = result.label;
    render(true, true);
    updateHash(true);
    if (selected.citationId) openSource(selected.citationId);
  }

  function moveSearchFocus(delta) {
    const buttons = [...searchResults.querySelectorAll('.search-result')];
    if (!buttons.length) return;
    let index = buttons.indexOf(document.activeElement);
    if (index < 0) index = delta > 0 ? -1 : 0;
    searchActiveIndex = (index + delta + buttons.length) % buttons.length;
    buttons.forEach((button, i) => {
      button.setAttribute('aria-selected', String(i === searchActiveIndex));
      button.classList.toggle('active', i === searchActiveIndex);
    });
    buttons[searchActiveIndex].focus();
  }

  function initializeFlows() {
    for (const flow of model.flows) {
      const option = element('option', '', flow.title);
      option.value = flow.id;
      flowPicker.append(option);
    }
  }

  function renderSequence(flow, parent, selectedNodeId = null, closeable = false) {
    const box = element('div', 'sequence');
    parent.append(box);
    const head = element('div', 'sequence-head');
    head.append(element('h3', '', flow.title));
    if (closeable) {
      const close = element('button', 'icon-button', '×');
      close.type = 'button';
      close.setAttribute('aria-label', 'Close flow view');
      close.addEventListener('click', () => {
        state.flowId = '';
        flowPicker.value = '';
        $('flow-view').hidden = true;
        $('flow-view').replaceChildren();
      });
      head.append(close);
    }
    box.append(head);
    const participants = [...new Set((flow.steps ?? []).flatMap((step) => [step.from, step.to]))];
    const diagram = element('div', 'sequence-diagram');
    diagram.style.setProperty('--participant-count', String(Math.max(participants.length, 1)));
    const actors = element('div', 'sequence-actors');
    actors.style.gridTemplateColumns = `repeat(${Math.max(participants.length, 1)}, minmax(128px, 1fr))`;
    for (const id of participants) {
      actors.append(element('span', 'sequence-actor', nodeById.get(id)?.name ?? id));
    }
    diagram.append(actors);
    box.append(diagram);
    for (const step of flow.steps ?? []) {
      const row = element('div', 'sequence-step');
      const track = element('div', 'sequence-track');
      track.style.gridTemplateColumns = `repeat(${Math.max(participants.length, 1)}, minmax(128px, 1fr))`;
      track.style.height = '60px';
      participants.forEach((id, index) => {
        const lifeline = element('span', 'sequence-lifeline');
        lifeline.style.gridColumn = String(index + 1);
        lifeline.setAttribute('aria-hidden', 'true');
        track.append(lifeline);
      });
      const from = participants.indexOf(step.from);
      const to = participants.indexOf(step.to);
      const message = element('div', `sequence-message${from === to ? ' self' : from > to ? ' reverse' : ''}`);
      message.style.gridRow = '1';
      message.style.height = '60px';
      if (from === to) {
        message.style.gridColumn = `${from + 1}`;
        message.append(element('span', 'sequence-loop', '↻'));
        message.append(element('span', 'sequence-message-label', step.text));
        message.setAttribute('aria-label', `Self-call on ${nodeById.get(step.from)?.name ?? step.from}: ${step.text}`);
      } else {
        const start = Math.min(from, to) + 1;
        const end = Math.max(from, to) + 2;
        message.style.gridColumn = `${start} / ${end}`;
        message.style.setProperty('--message-inset', `${50 / (Math.abs(from - to) + 1)}%`);
        message.append(element('span', 'sequence-message-label', step.text));
        message.setAttribute('aria-label',
          `${step.text}: ${nodeById.get(step.from)?.name ?? step.from} to ${nodeById.get(step.to)?.name ?? step.to}`);
      }
      track.append(message);
      row.append(track);
      const detail = element('div', 'sequence-caption');
      addCitationButtons(detail, [].concat(step.cite ?? []));
      row.append(detail);
      diagram.append(row);
      const labelHeight = message.querySelector('.sequence-message-label').getBoundingClientRect().height;
      if (from === to) {
        const rowHeight = 36 + labelHeight + 5;
        track.style.height = `${rowHeight}px`;
        message.style.height = `${rowHeight}px`;
      } else {
        const arrowY = labelHeight + 8;
        const rowHeight = arrowY + 16;
        message.style.setProperty('--arrow-y', `${arrowY}px`);
        track.style.height = `${rowHeight}px`;
        message.style.height = `${rowHeight}px`;
      }
    }
    if (!participants.length) {
      box.append(element('p', 'test-empty', 'No sequence steps are recorded.'));
    }
    if (selectedNodeId && !nav.flowMatchesNode(model, flow, selectedNodeId)) {
      box.classList.add('not-direct');
    }
  }

  function showFlow(flowId) {
    const flow = model.flows.find((item) => item.id === flowId);
    const root = $('flow-view');
    root.replaceChildren();
    root.hidden = !flow;
    if (flow) renderSequence(flow, root, null, true);
  }

  function renderImplementation(node) {
    const root = $('flow-view');
    root.replaceChildren();
    root.hidden = false;
    const intro = element('section', 'detail-section');
    intro.append(element('p', 'eyebrow', 'Implementation view'), element('h2', '', node.name));
    if (node.summary?.text) {
      const p = element('p', '', node.summary.text);
      addCitationButtons(p, [].concat(node.summary.cite ?? []));
      intro.append(p);
    }
    addNodeMeta(intro, node);
    root.append(intro);

    const testCitationIds = new Set(citationsOf(node.tests ?? []));
    const citationGroups = [
      { title: 'Source functions and types', matches: (citation) =>
        !testCitationIds.has(citation.id) && !/^tests\//i.test(citation.path) &&
        !/(?:^docs\/|.*\.(?:md|toml|ya?ml|json)$)/i.test(citation.path) },
      { title: 'Tests', matches: (citation) =>
        testCitationIds.has(citation.id) || /^tests\//i.test(citation.path) ||
        (node.tests ?? []).some((fact) =>
          typeof fact?.text === 'string' && fact.text.toLowerCase().includes(citation.symbol.toLowerCase())) },
      { title: 'Documents and manifests', matches: (citation) =>
        /(?:^docs\/|.*\.(?:md|toml|ya?ml|json)$)/i.test(citation.path) },
    ];
    const cited = nodeCitationIds(node)
      .map((id) => ({ id, ...model.citations[id] }))
      .filter((citation) => citation.ref);
    for (const group of citationGroups) {
      const section = element('section', 'detail-section');
      section.append(element('h3', '', group.title));
      const list = element('div', 'citation-list');
      const entries = cited.filter(group.matches);
      if (!entries.length) list.append(element('p', 'test-empty', 'No citations in this group.'));
      for (const citation of entries) {
        const button = element('button', 'citation-link citation-entry', citation.ref);
        button.type = 'button';
        button.addEventListener('click', () => openSource(citation.id));
        list.append(button);
      }
      section.append(list);
      root.append(section);
    }

    const related = model.flows.filter((flow) => nav.flowMatchesNode(model, flow, node.id));
    const sequenceSection = element('section', 'detail-section');
    sequenceSection.append(element('h3', '', 'Call sequences'));
    if (!related.length) sequenceSection.append(element('p', '', 'No recorded sequence includes this component.'));
    root.append(sequenceSection);
    related.forEach((flow) => renderSequence(flow, sequenceSection, node.id));

    const execution = [...(node.execution ?? []), ...(node.state ?? [])];
    addFactList(root, 'Execution, threads, and ownership', execution,
      { emptyText: 'No execution or ownership details are recorded.' });
    addFactList(root, 'Event flow', node.flow ?? [],
      { emptyText: 'No event-flow details are recorded.' });
    addFactList(root, 'Directly related tests', node.tests ?? [],
      { emptyText: 'No direct tests are recorded.', emptyClass: 'test-empty' });
    const neighbors = model.edges.filter((edge) => edge.from === node.id || edge.to === node.id);
    const edgeSection = element('section', 'detail-section');
    edgeSection.append(element('h3', '', 'Direct relationships'));
    if (!neighbors.length) edgeSection.append(element('p', '', 'No direct relationships are recorded.'));
    neighbors.forEach((edge) => {
      const button = element('button', 'edge-item', `${nodeById.get(edge.from)?.name} → ${nodeById.get(edge.to)?.name} · ${edge.label}`);
      button.type = 'button';
      button.addEventListener('click', () => {
        state.level = 'module';
        state.focusId = node.parent ?? node.id;
        state.selectedId = node.id;
        state.selectedEdge = edge.id;
        render(true, true);
        updateHash(true);
      });
      edgeSection.append(button);
    });
    root.append(edgeSection);
  }

  function render(fit = false, forceDense = false) {
    renderBreadcrumbs();
    const nodeId = state.level === 'overview' ? state.selectedId : (state.focusId ?? state.selectedId);
    const node = nodeId ? nodeById.get(nodeId) : null;
    const title = state.level === 'implementation' ? `Implementation · ${node?.name ?? ''}` :
      state.level === 'module' ? `Module view · ${node?.name ?? ''}` : 'System overview';
    $('view-title').textContent = title;
    $('model-summary').textContent = state.level === 'overview'
      ? model.summary : state.level === 'module'
        ? 'Module internals, related boundaries, public APIs, state, and dependencies.'
        : 'Source anchors, execution paths, event behavior, and tests.';
    renderGraph(fit, forceDense);
    if (state.level === 'implementation' && node) renderImplementation(node);
    else if (!state.flowId) {
      $('flow-view').hidden = true;
      $('flow-view').replaceChildren();
    } else showFlow(state.flowId);
    renderDetails();
  }

  function focusNeighbor(id, key) {
    const visible = nav.visibleNodes(model, state);
    const index = visible.findIndex((node) => node.id === id);
    const step = key === 'ArrowRight' || key === 'ArrowDown' ? 1 : -1;
    const next = visible[(index + step + visible.length) % visible.length];
    svg.querySelector(`[data-id="${CSS.escape(next.id)}"]`)?.focus();
  }

  function applyFiltersToForm() {
    for (const [field, elementId] of [['crate', 'crate-filter'], ['platform', 'platform-filter'],
      ['boundary', 'boundary-filter'], ['linuxOnly', 'linux-filter']]) {
      $(elementId).value = state.filters[field] ?? (field === 'linuxOnly' ? 'all' : '');
    }
  }

  function initializeEvents() {
    $('expand-all').addEventListener('click', () => {
      state.expanded = model.nodes.filter((node) => nav.hasChildren(model, node.id)).map((node) => node.id);
      render(true);
      updateHash(true);
    });
    $('collapse-all').addEventListener('click', () => {
      state.expanded = [];
      render(true);
      updateHash(true);
    });
    $('reset-filters').addEventListener('click', () => {
      state.filters = { crate: '', platform: '', boundary: '', linuxOnly: 'all' };
      applyFiltersToForm();
      renderGraph(true);
    });
    $('zoom-in').addEventListener('click', () => zoomAt(.2, graphFrame.clientWidth / 2, graphFrame.clientHeight / 2));
    $('zoom-out').addEventListener('click', () => zoomAt(-.2, graphFrame.clientWidth / 2, graphFrame.clientHeight / 2));
    $('fit-view').addEventListener('click', () => fitGraph(true, true));
    $('close-details').addEventListener('click', () => {
      clearSelection();
    });
    $('close-source').addEventListener('click', () => sourceDialog.close());
    $('copy-reference').addEventListener('click', async () => {
      if (!sourceCitation) return;
      const button = $('copy-reference');
      try {
        await navigator.clipboard.writeText(sourceCitation.ref);
        button.textContent = 'Copied';
      } catch {
        const field = element('textarea');
        field.value = sourceCitation.ref;
        field.setAttribute('readonly', '');
        field.style.position = 'fixed';
        field.style.opacity = '0';
        document.body.append(field);
        field.select();
        try {
          button.textContent = document.execCommand('copy') ? 'Copied' : 'Copy unavailable';
        } catch {
          button.textContent = 'Copy unavailable';
        }
        field.remove();
      }
      setTimeout(() => { button.textContent = 'Copy reference'; }, 1400);
    });
    $('theme-toggle').addEventListener('click', () => {
      const root = document.documentElement;
      const current = root.dataset.theme || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light');
      root.dataset.theme = current === 'dark' ? 'light' : 'dark';
      localStorage.setItem('architecture-map-theme', root.dataset.theme);
    });
    const savedTheme = localStorage.getItem('architecture-map-theme');
    if (savedTheme) document.documentElement.dataset.theme = savedTheme;
    searchInput.addEventListener('input', () => renderSearch(searchInput.value));
    searchInput.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') {
        searchResults.hidden = true;
        searchInput.blur();
      } else if (event.key === 'ArrowDown') {
        event.preventDefault();
        moveSearchFocus(1);
      } else if (event.key === 'ArrowUp') {
        event.preventDefault();
        moveSearchFocus(-1);
      }
    });
    searchResults.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') {
        searchResults.hidden = true;
        searchInput.focus();
      } else if (event.key === 'ArrowDown') {
        event.preventDefault();
        moveSearchFocus(1);
      } else if (event.key === 'ArrowUp') {
        event.preventDefault();
        if (document.activeElement === searchResults.querySelector('.search-result')) searchInput.focus();
        else moveSearchFocus(-1);
      } else if (event.key === 'Enter' && document.activeElement.matches('.search-result')) {
        event.preventDefault();
        document.activeElement.click();
      }
    });
    flowPicker.addEventListener('change', () => {
      state.flowId = flowPicker.value;
      showFlow(state.flowId);
    });
    document.addEventListener('keydown', (event) => {
      if (event.key === '/' && !['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement.tagName)) {
        event.preventDefault();
        searchInput.focus();
      } else if (event.key === 'Escape') {
        searchResults.hidden = true;
        if (sourceDialog.open) sourceDialog.close();
        else if (detailPanel.classList.contains('open')) {
          clearSelection();
        }
      }
    });
    window.addEventListener('popstate', () => {
      const next = nav.parseHash(location.hash, model);
      Object.assign(state, next);
      state.filters = state.filters ?? { crate: '', platform: '', boundary: '', linuxOnly: 'all' };
      render(true, true);
    });
    window.addEventListener('hashchange', () => {
      const next = nav.parseHash(location.hash, model);
      Object.assign(state, next);
      render(true, true);
    });
    svg.addEventListener('pointerdown', (event) => {
      if (event.button !== 0) return;
      drag = { x: event.clientX, y: event.clientY, panX, panY, moved: false };
    });
    window.addEventListener('pointermove', (event) => {
      if (!drag) return;
      const rect = svg.getBoundingClientRect();
      const dx = event.clientX - drag.x;
      const dy = event.clientY - drag.y;
      if (Math.abs(dx) + Math.abs(dy) > 4) drag.moved = true;
      if (!drag.moved) return;
      if (!svg.hasPointerCapture(event.pointerId)) svg.setPointerCapture(event.pointerId);
      panX = drag.panX + dx * graphBounds.width / rect.width;
      panY = drag.panY + dy * graphBounds.height / rect.height;
      setGraphTransform();
      svg.classList.add('dragging');
    });
    window.addEventListener('pointerup', () => {
      if (drag?.moved) {
        ignoreNextClick = true;
        setTimeout(() => { ignoreNextClick = false; }, 0);
      }
      drag = null;
      svg.classList.remove('dragging');
    });
    window.addEventListener('pointercancel', () => {
      drag = null;
      svg.classList.remove('dragging');
    });
    window.addEventListener('resize', () => {
      if (!graphFrame.hidden) fitGraph();
    });
    svg.addEventListener('wheel', (event) => {
      event.preventDefault();
      const rect = svg.getBoundingClientRect();
      zoomAt(event.deltaY < 0 ? .12 : -.12, event.clientX - rect.left, event.clientY - rect.top);
    }, { passive: false });
  }

  function zoomAt(delta, clientX, clientY) {
    const rect = svg.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const x = clientX / rect.width * graphBounds.width + graphBounds.x;
    const y = clientY / rect.height * graphBounds.height + graphBounds.y;
    const old = zoom;
    zoom = Math.min(3.2, Math.max(.35, zoom + delta));
    const ratio = zoom / old;
    panX = x - (x - panX) * ratio;
    panY = y - (y - panY) * ratio;
    setGraphTransform();
  }

  function initialize() {
    document.title = model.title;
    $('model-summary').textContent = model.summary;
    initializeFilters();
    initializeFlows();
    renderLegend();
    initializeEvents();
    applyFiltersToForm();
    const flow = model.flows.find((item) => item.id === state.flowId);
    if (flow) flowPicker.value = flow.id;
    render(true);
    if (flow) showFlow(flow.id);
  }

  initialize();
})();
