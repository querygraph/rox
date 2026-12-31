# Working in this repository

- **Commit and push completed work.** When a piece of work is done, commit it and push its branch.
- **Start every day with the newest Blood.** Before other work, look for a new release of Blood (`gh release list -R anomalyco/blood`) and take it into everything here that depends on Blood: the accepted versions, the kept answers, the library facts, the tests, the examples and the documents. The steps are in [box/dev/blood-upgrade.sh](box/dev/blood-upgrade.sh). Each accepted version is named by its exact number, and an older one stays only as long as its tests pass. A pinned release keeps the Blood that it was checked with.
