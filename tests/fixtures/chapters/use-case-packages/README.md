# Use case packages

The example of the design of the use case packages: Loan Approval, a use case
of the capability Lending, with a part for each of the three ways of
packaging.

| Use case | States | Is packaged |
| --- | --- | --- |
| Lending | nothing | alone: it is a root |
| Loan Approval | nothing | alone: a capability includes no parts |
| Credit Check | with its parent only | with Loan Approval |
| Affordability Rules | with its parent and alone | with Loan Approval, and alone |
| Fraud Screening | alone | alone |
| Device Check | nothing | with Fraud Screening: the default of Use Case, which its stereotype Check is a kind of |

So there are four packages, those of the drawing in the design: Lending, Loan Approval with Credit Check
and Affordability Rules, Affordability Rules, and Fraud Screening with Device
Check. `tests/collecting/use_case_packages.rs` checks the files of each.

`reference/stereotypes.ttl` restates the packaging rules that the EKGF Use
Case Ontology gives its stereotypes, as of commit
`257a9885fef8afa41970e36e7cf1c66e61783523` of EKGF/ekg-ontologies.
