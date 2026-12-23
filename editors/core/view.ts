import * as vscode from 'vscode'
import type {Adapter, Row} from './types.ts'

function item(row: Row, prefix: string) {
  const tree = new vscode.TreeItem(row.label, !row.children ? vscode.TreeItemCollapsibleState.None :
    row.open ? vscode.TreeItemCollapsibleState.Expanded : vscode.TreeItemCollapsibleState.Collapsed)
  tree.iconPath = new vscode.ThemeIcon(row.icon || 'circle-outline')
  tree.description = row.detail ?? (row.children ? String(row.children.length) : '')
  if (row.tooltip) tree.tooltip = row.tooltip
  if (row.place) tree.command = {title: 'Go to source', command: prefix + '.goToSource', arguments: [row.place]}
  if (row.run) tree.command = {title: row.label, command: prefix + '.' + row.run, arguments: row.arguments || []}
  return tree
}

export class Results implements vscode.TreeDataProvider<Row> {
  adapter: Pick<Adapter, 'id'>
  changed: vscode.EventEmitter<void>
  onDidChangeTreeData: vscode.Event<void>
  view: vscode.TreeView<Row>
  rows: Row[] = []

  constructor(context: vscode.ExtensionContext, adapter: Pick<Adapter, 'id'>) {
    this.adapter = adapter
    this.changed = new vscode.EventEmitter()
    this.onDidChangeTreeData = this.changed.event
    this.view = vscode.window.createTreeView(adapter.id + '.results', {treeDataProvider: this})
    context.subscriptions.push(this.view, this.changed)
    this.reset()
  }
  getTreeItem(row: Row) { return item(row, this.adapter.id) }
  getChildren(row?: Row) { return row ? row.children || [] : this.rows }
  getParent() { return undefined }
  set(rows: Row[], reveal = false) {
    this.rows = rows
    this.changed.fire()
    if (reveal && rows[0]) this.view.reveal(rows[0], {focus: false, select: false}).then(undefined, () => {})
  }
  reset(reason?: string) {
    this.set([...(reason ? [{label: reason, icon: 'info'}] : []), {label: 'Verify a function…', icon: 'verified', run: 'selectFunction'}])
  }
}

