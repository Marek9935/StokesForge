// The page tree of the sidebar (#781). mdBook builds it on DOMContentLoaded and
// only folds third-level headings, shut until scrolled to. Here everything is
// open, any heading with three or more children can be folded, and so can the
// current chapter, by clicking its name again (no arrow on its row).
document.addEventListener('DOMContentLoaded', () => {
    const box = document.querySelector('mdbook-sidebar-scrollbox');
    const tree = box && box.querySelector('.on-this-page');
    if (!tree) {
        return;
    }
    tree.querySelectorAll('.header-toggle').forEach(toggle => toggle.remove());

    // A button on the row of `item` that hides what is under it.
    function addFold(item, row) {
        const link = row.querySelector('a');
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'sf-fold';
        button.setAttribute('aria-label', 'Fold ' + link.textContent.trim());
        button.setAttribute('aria-expanded', 'true');
        const flip = () => {
            const folded = item.classList.toggle('sf-folded');
            button.setAttribute('aria-expanded', String(!folded));
        };
        button.addEventListener('click', flip);
        row.appendChild(button);
    }

    tree.querySelectorAll('li.header-item').forEach(item => {
        if (item.querySelectorAll(':scope > ol > li').length >= 3) {
            addFold(item, item.querySelector(':scope > .chapter-link-wrapper'));
        }
    });

    const row = tree.previousElementSibling;
    if (tree.querySelectorAll(':scope > ol > li').length >= 3) {
        const link = row.querySelector('a');
        link.setAttribute('aria-expanded', 'true');
        const flip = () => {
            const folded = row.parentElement.classList.toggle('sf-folded');
            link.setAttribute('aria-expanded', String(!folded));
        };
        link.addEventListener('click', event => {
            // Ctrl or Shift click still opens the page elsewhere.
            if (event.ctrlKey || event.metaKey || event.shiftKey) {
                return;
            }
            event.preventDefault();
            event.stopPropagation();
            flip();
        });
    }
});

// Each page is a full load: fetch it when the pointer reaches its link, so that
// the click finds it ready. Over file:// there is nothing to fetch ahead.
document.addEventListener('pointerover', event => {
    const link = event.target.closest('mdbook-sidebar-scrollbox a[href], a.nav-chapters, a.mobile-nav-chapters');
    if (!link || !location.protocol.startsWith('http')) {
        return;
    }
    const url = link.href.split('#')[0];
    if (url === location.href.split('#')[0] || document.querySelector(`link[href="${url}"]`)) {
        return;
    }
    const hint = document.createElement('link');
    hint.rel = 'prefetch';
    hint.href = url;
    document.head.appendChild(hint);
});
