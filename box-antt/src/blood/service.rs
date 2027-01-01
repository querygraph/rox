//! An effect requirement names a service, never a particular implementation.
//! Every reached call gets its own universally quantified normal reply.
use super::{Around, Expr, Reader, Ty, signed, signed_width, spelling, tokens, width};
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;

#[derive(Clone)]
pub(super) struct Operation {
    name: String,
    binding: Reply,
    arguments: Vec<Ty>,
    result: Ty,
}

#[derive(Clone, Debug, serde::Serialize)]
pub(crate) struct Reply {
    pub owner: String,
    signature: String,
    result: String,
}

impl Reply {
    pub fn matches(&self, text: &str) -> bool {
        tokens(text).is_ok_and(|(ts, _)| spelling(&ts) == self.signature)
    }
}

fn word(t: &str) -> Result<Ty> {
    width(t).map(Ty::Word).or_else(|| signed_width(t).map(signed)).with_context(|| format!("unsupported service value type {t}"))
}

impl Reader<'_, '_> {
    pub(super) fn services(&mut self) -> Result<()> {
        self.need("{")?;
        while !self.eat("}") {
            let path = self.path()?;
            // Blood confirms a caller edge to the service binding. An operation
            // has no separate caller list. Read its type from that binding.
            let (name, found) = self.reference(&path)?;
            let text = found.map_err(|why| anyhow::anyhow!("unsupported service {name}: {why}"))?;
            let mut service = Reader::open(self.shared, &name, text)?;
            let head = service.pos;
            if !service.eat("pub") {
                service.eat("priv");
            }
            ensure!(service.eat("service"), "unsupported needs entry {name}, expected a service");
            let short = service.ident()?;
            ensure!(service.full(short) == name, "unexpected service binding for {name}");
            service.need("{")?;
            while !service.eat("}") {
                let start = service.pos;
                service.need("fn")?;
                let method = service.ident()?;
                let qualified = format!("{name}.{method}");
                service.need("(")?;
                let mut arguments = vec![];
                while !service.eat(")") {
                    ensure!(!matches!(service.peek(), "mut" | "move" | "view"), "unsupported service parameter of {qualified}");
                    service.ident()?;
                    service.need(":")?;
                    arguments.push(word(service.take()?)?);
                    if !service.eat(",") {
                        service.need(")")?;
                        break;
                    }
                }
                ensure!(service.eat("->"), "unsupported result of service operation {qualified}");
                let result = word(service.take()?)?;
                ensure!(service.eat(";"), "unsupported {} on service operation {qualified}", service.peek());
                let binding = Reply { owner: name.clone(), signature: spelling(&service.ts[start..service.pos]), result: result.to_string() };
                let op = Operation { name: qualified, binding, arguments, result };
                ensure!(self.operations.insert(format!("{path}.{method}"), op).is_none(), "duplicate service operation {path}.{method}");
            }
            ensure!(service.pos == service.ts.len(), "trailing tokens after service {name}");
            let declaration = spelling(&service.ts[head..]);
            self.shared.used.insert(name.clone(), format!("{name}: {declaration}"));
            self.shared.services.insert(name);
            if !self.eat(",") {
                self.need("}")?;
                break;
            }
        }
        Ok(())
    }

    pub(super) fn service_call(&mut self, operation: Operation) -> Result<Expr> {
        let Operation { name, binding, arguments, result } = operation;
        ensure!(!self.asks && self.ret.is_some(), "unsupported service operation {name} in a contract");
        if self.check.is_none() {
            bail!(Around(self.shared.open.last().cloned().unwrap_or_default()));
        }
        self.need("(")?;
        // Keep the argument bindings even though the reply may be arbitrary.
        // A trap in an argument is still a trap in the caller.
        self.arguments(&arguments)?;
        let note = format!("{name}: each call that returns normally can give any {result}, independently of all other calls");
        self.shared.loops.insert((format!("service {name}"), usize::MAX), (note, BTreeMap::new()));
        self.shared.replies.insert(name.clone(), binding);
        let slot = self.fresh(format!("reply {} from {name}", self.shared.fresh.len() + 1), &result);
        Ok(Expr::var(slot, result))
    }
}

#[cfg(test)]
mod tests {
    use crate::blood::{Known, read};

    fn service(text: &str) -> Known {
        Known::from([("reading.Meter".to_owned(), Ok(format!("namespace reading;\npub service Meter {{ {text} }}")))])
    }

    #[test]
    fn service_replies_are_independent() {
        let known = service("fn read() -> u8;");
        let function =
            read("reading.compare", "namespace reading; pub fn compare() -> bool needs { Meter } ensures { r => r } { Meter.read() == Meter.read() }", &known)
                .unwrap();
        let reply = &function.replies["reading.Meter.read"];
        assert_eq!(reply.result, "u8");
        assert!(reply.matches("fn read( ) -> u8;"));
        assert!(!reply.matches("fn read() -> u16;"));
        assert_eq!(function.params.len(), 2);
        assert_ne!(function.slots[0], function.slots[1]);
        assert!(function.edges.contains(&("reading.compare".into(), "reading.Meter".into())));
        assert!(!function.plain());
        let m = crate::model::lower(&function).unwrap();
        assert!(m.claims[0].cert.as_ref().unwrap().answer.is_ok());
        assert!(m.claims[1].cert.is_err());
    }

    #[test]
    fn unsupported_service_shapes_have_no_model() {
        let code = "namespace reading; fn f() -> u8 needs { Meter } { Meter.read() }";
        for operation in [
            "fn read() -> u8 fails { Failure };",
            "fn read() -> u8 ensures { r => r < 9 };",
            "fn read(mut x: u8) -> u8;",
            "fn read() -> [u8];",
            "fn read() -> u8; fn read() -> bool;",
            "fn missing() -> u8;",
        ] {
            assert!(read("reading.f", code, &service(operation)).is_err(), "{operation}");
        }
        let other = Known::from([("reading.Meter".to_owned(), Ok("namespace reading; pub service Other { fn read() -> u8; }".into()))]);
        assert!(read("reading.f", code, &other).is_err());
    }
}
