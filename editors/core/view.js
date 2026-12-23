'use strict'

const vscode = require('vscode')

// An adapter describes a row as {label, icon, detail, tooltip, place, run, children, open}, without VS Code's types.
function item(row, prefix) {
  const tree = new vscode.TreeItem(row.label, !row.children ? vscode.TreeItemCollapsibleState.None :
    row.open ? vscode.TreeItemCollapsibleState.Expanded : vscode.TreeItemCollapsibleState.Collapsed)
  tree.iconPath = new vscode.ThemeIcon(row.icon || 'circle-outline')
  tree.description = row.detail ?? (row.children ? String(row.children.length) : '')
  if (row.tooltip) tree.tooltip = row.tooltip
  if (row.place) tree.command = {title: 'Go to source', command: prefix + '.goToSource', arguments: [row.place]}
  if (row.run) tree.command = {title: row.label, command: prefix + '.' + row.run, arguments: row.arguments || []}
  return tree
}

class Results {
  constructor(context, adapter) {
    this.adapter = adapter
    this.changed = new vscode.EventEmitter()
    this.onDidChangeTreeData = this.changed.event
    this.view = vscode.window.createTreeView(adapter.id + '.results', {treeDataProvider: this})
    context.subscriptions.push(this.view, this.changed)
    this.reset()
  }
  getTreeItem(row) { return item(row, this.adapter.id) }
  getChildren(row) { return row ? row.children || [] : this.rows }
  getParent() { return undefined }
  set(rows, reveal = false) {
    this.rows = rows
    this.changed.fire()
    if (reveal && rows[0]) this.view.reveal(rows[0], {focus: false, select: false}).then(undefined, () => {})
  }
  reset(reason) {
    this.set([...(reason ? [{label: reason, icon: 'info'}] : []), {label: 'Verify a function…', icon: 'verified', run: 'selectFunction'}])
  }
}

module.exports = {Results}
