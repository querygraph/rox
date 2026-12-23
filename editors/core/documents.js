'use strict'

const {workspace, Uri} = require('vscode')
const {hash} = require('./text')

// Read-only text shown beside the project. Closing a document releases it.
function documents(context, scheme) {
  const texts = new Map()
  context.subscriptions.push(
    workspace.registerTextDocumentContentProvider(scheme, {provideTextDocumentContent: uri => texts.get(uri.toString())}),
    workspace.onDidCloseTextDocument(doc => { if (doc.uri.scheme === scheme) texts.delete(doc.uri.toString()) }))
  return (filename, text) => {
    const uri = Uri.from({scheme, path: '/' + filename, query: hash(text)})
    texts.set(uri.toString(), text)
    return uri
  }
}

module.exports = {documents}
