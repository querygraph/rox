import type {ExtensionContext} from 'vscode'
import {install} from '../../editor.ts'
import {adapter} from './adapter.ts'

export const activate = (context: ExtensionContext) => install(context, adapter)
