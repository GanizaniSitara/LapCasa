// Sidebar hierarchy only: keep the photo-bearing folder population and disk order.
// No filesystem queries or changes to the continuous photo timeline are needed.
export type SidebarFolder = {
  id: number; album_id: number; name: string; path: string; count: number;
  is_favorite: boolean; has_subfolders: boolean;
};
export type FolderDisplayRow = {
  type: 'folder'; key: string; folder: SidebarFolder; children: SidebarFolder[];
  parentKey: string | null; depth: number; hasChildren: boolean;
};

const normalizedPath = (path: string) => path.replace(/\\/g, '/').replace(/\/+$/, '');
const pathKey = (albumId: number, path: string) => `${albumId}:${normalizedPath(path)}`;
const pathDepth = (path: string) => normalizedPath(path).split('/').filter(Boolean).length;

export function folderDisplayHierarchy(folders: SidebarFolder[], albumPaths: Record<number, string>): FolderDisplayRow[] {
  const byPath = new Map(folders.map(folder => [pathKey(folder.album_id, folder.path), folder]));
  const result: FolderDisplayRow[] = folders.map(folder => {
    const root = normalizedPath(albumPaths[folder.album_id] || '');
    let parent = normalizedPath(folder.path);
    let parentKey: string | null = null;
    while (parent.includes('/')) {
      parent = parent.slice(0, parent.lastIndexOf('/'));
      if (root && parent !== root && !parent.startsWith(root + '/')) break;
      if (byPath.has(pathKey(folder.album_id, parent))) {
        parentKey = pathKey(folder.album_id, parent);
        break;
      }
    }
    return {
      type: 'folder', key: pathKey(folder.album_id, folder.path), folder, children: [folder],
      parentKey, depth: root ? Math.max(0, pathDepth(folder.path) - pathDepth(root)) : 0,
      hasChildren: false,
    };
  });
  const rowsByKey = new Map(result.map(row => [row.key, row]));
  for (const row of result) {
    const parent = row.parentKey ? rowsByKey.get(row.parentKey) : null;
    if (parent) parent.hasChildren = true;
  }
  return result;
}

export function visibleFolderDisplayRows(hierarchy: FolderDisplayRow[], collapsedKeys: string[], filterText = '', favoritesOnly = false) {
  const query = filterText.trim().toLocaleLowerCase();
  const filtering = Boolean(query || favoritesOnly);
  const collapsed = new Set(collapsedKeys);
  const byKey = new Map(hierarchy.map(row => [row.key, row]));
  const included = new Set<string>();
  for (const row of hierarchy) {
    const folder = row.folder;
    if (favoritesOnly && !folder.is_favorite) continue;
    if (query && !folder.name.toLocaleLowerCase().includes(query)
      && !(/[\\/]/.test(query) && normalizedPath(folder.path).toLocaleLowerCase().includes(query.replace(/\\/g, '/')))) continue;
    included.add(row.key);
    if (filtering) {
      let parent = row.parentKey;
      while (parent) {
        included.add(parent);
        parent = byKey.get(parent)?.parentKey || null;
      }
    }
  }
  return hierarchy.filter(row => {
    if (!included.has(row.key)) return false;
    if (filtering) return true; // Reveal matches without changing saved expansion.
    let parent = row.parentKey;
    while (parent) {
      if (collapsed.has(parent)) return false;
      parent = byKey.get(parent)?.parentKey || null;
    }
    return true;
  });
}
