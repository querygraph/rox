import {Uri, workspace} from 'vscode'
import type {ExtensionContext} from 'vscode'
import {hash} from './text.ts'

// Read-only text shown beside the project. Closing a document releases it.
export function documents(context: ExtensionContext, scheme: string) {
  const texts = new Map<string, string>()
  context.subscriptions.push(
    workspace.registerTextDocumentContentProvider(scheme, {provideTextDocumentContent: uri => texts.get(uri.toString())}),
    workspace.onDidCloseTextDocument(doc => { if (doc.uri.scheme === scheme) texts.delete(doc.uri.toString()) }))
  return (filename: string, text: string) => {
    const uri = Uri.from({scheme, path: '/' + filename, query: hash(text)})
    texts.set(uri.toString(), text)
    return uri
  }
}

