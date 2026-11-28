export function attachSearchReasons(file: any, reasons: any[] = [], cameraOnly = false) {
  const ordered = cameraOnly ? reasons : [...reasons.filter(reason => reason.source !== 'camera'), ...reasons.filter(reason => reason.source === 'camera')];
  const labels = ordered.map(reason => `${reason.field}: ${reason.value}`);
  return { ...file, search_match_label: labels.join('; '), search_match_section: cameraOnly ? 'camera' : 'text' };
}

export function partitionTextMatches(files: any[]) {
  const text = files.filter(file => file.search_match_section !== 'camera');
  const camera = files.filter(file => file.search_match_section === 'camera');
  return { text, camera, ordered: [...text, ...camera] };
}
