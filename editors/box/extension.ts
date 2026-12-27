import type {ExtensionContext} from 'vscode'
import {adapter} from './adapter.ts'
import {install} from './core/editor.ts'

export const activate = (context: ExtensionContext) => install(context, adapter)
