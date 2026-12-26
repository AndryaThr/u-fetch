# Administration du site (plan 80)
admin-title = u-fetch administration
admin-email = Email
admin-password = Password
admin-code = Code from your authentication app, or a recovery code
admin-login = Log in
admin-logout = Log out
admin-logout-all = Log out everywhere
admin-dashboard = Dashboard
admin-feedback = Feedback
admin-audit = Activity log
admin-cancel = Cancel
admin-back = Back to the list

# Tableau de bord
admin-period = Period
admin-days = { $count } days
admin-from = From
admin-to = To
admin-date = Date
admin-table = Values as a table
admin-total-views = Page views
admin-total-visitors = Visitors per day, added up
admin-total-downloads = Downloads
admin-total-openApp = Clicks on “Open the web app”
admin-total-feedback = Feedback received
admin-before = Previous period: { $count }
admin-estimates = These figures are estimates: robots, resumed downloads and browsers that refuse tracking are left out, and packages taken from GitHub or a package manager are not counted.
admin-visits = Visits to the site
admin-weekly = Feedback per week
admin-split-feedback-kind = Feedback by type
admin-split-feedback-status = Feedback by status
admin-split-page = Most read pages
admin-split-referrer = Site of origin
admin-split-language = Visitors' languages
admin-split-browser = Browsers
admin-split-system = Visitors' systems
admin-split-download-version = Downloads by version
admin-split-download-system = Downloads by system
admin-split-download-kind = Downloads by package type
admin-other = Other
admin-nothing = Nothing in this period.
admin-each-download = Each download
admin-file = File
admin-package = Package

# Tri des feedbacks
admin-search = Search
admin-all = All
admin-reset = Clear filters
admin-kind = Type
admin-status = Status
admin-version = Version
admin-system = System
admin-language = Language
admin-found = { $count ->
    [one] { $count } feedback
   *[other] { $count } feedbacks
}
admin-chosen = { $count } selected
admin-choose = Select { $ticket }
admin-choose-all = Select the whole page
admin-newest-first = Date, newest first
admin-oldest-first = Date, oldest first
admin-pages = Pages
admin-page = Page { $page } of { $pages }
admin-previous = Previous
admin-next = Next
admin-export = Export as { $format }
admin-export-text = The file holds the { $count } feedbacks of this list, email addresses included.
admin-delete = Delete
admin-delete-text = { $count ->
    [one] This feedback will be deleted for good.
   *[other] These { $count } feedbacks will be deleted for good.
}
admin-status-new = New
admin-status-todo = To do
admin-status-in-progress = In progress
admin-status-done = Done
admin-status-rejected = Rejected
admin-status-not-planned = Not planned
admin-status-undecided = Undecided
admin-status-maybe = Maybe
admin-status-duplicate = Duplicate
admin-new-status = New status
admin-original = Original's number
admin-duplicates = Duplicates
admin-apply = Apply
admin-facts = Details
admin-ticket = Number
admin-received = Received
admin-closed = Closed
admin-source = Sent from
admin-source-desktop = Desktop app
admin-source-web = Web app
admin-source-site = Site
admin-sort = Sorting
admin-note = Internal note
admin-save-note = Save the note
admin-history = Changes of status

# Journal
admin-action = Action
admin-detail = Detail
admin-action-login = Login
admin-action-login-failed = Login refused
admin-action-recovery-code = Recovery code used
admin-action-logout = Logout
admin-action-logout-all = Logout everywhere
admin-action-update = Feedback changed
admin-action-delete = Feedback deleted
admin-action-export = Feedback exported

# Refus du serveur
admin-error-login = Email, password or code refused.
admin-error-password = Password refused.
admin-error-session = Your session has ended. Log in again.
admin-error-too-many = Too many attempts. Try again in { $seconds } s.
admin-error-original = This number is not the one of an original: it is unknown, itself a duplicate, or part of your selection.
admin-error-not-found = This feedback no longer exists.
admin-error-offline = The server cannot be reached.
admin-error-other = The server refused ({ $code }).
admin-original-example = UF-XXXX-XXXX
