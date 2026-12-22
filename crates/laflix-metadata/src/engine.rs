//! Catalog, metadata, discover and search engine over installed add-ons.

use std::sync::Arc;
use std::time::Duration;

use futures::stream::{self, StreamExt};
use laflix_addons::AddonManager;
use laflix_core::{
    AddonStatus, CatalogDef, CatalogPage, CatalogRef, CatalogRefDto, CatalogSection,
    DiscoverFilters, InstalledAddon, LaflixError, ManifestCatalog, MediaSummary, MediaType,
    MetaDetail, Result, SearchResponse, SectionLayout,
};
use serde_json::Value;

use crate::cache::MetadataCache;

const META_CONCURRENCY: usize = 4;
const SEARCH_CONCURRENCY: usize = 8;

struct ResolvedCatalog {
    addon: InstalledAddon,
    catalog: ManifestCatalog,
}

/// Unified metadata engine for LAFLIX. Reads only through [`AddonManager`]'s
/// operational add-ons, normalizes everything to `laflix-core` models and
/// caches pages/detail via the configured [`MetadataCache`].
pub struct MetadataEngine {
    addons: Arc<AddonManager>,
    cache: Arc<dyn MetadataCache>,
    cache_ttl_secs: u64,
    addon_timeout: Duration,
}

impl MetadataEngine {
    pub fn new(
        addons: Arc<AddonManager>,
        cache: Arc<dyn MetadataCache>,
        cache_ttl_secs: u64,
        addon_timeout: Duration,
    ) -> Self {
        Self {
            addons,
            cache,
            cache_ttl_secs,
            addon_timeout,
        }
    }

    // -- catalog discovery -------------------------------------------------

    /// Enabled, reachable add-ons with network permission, sorted by name.
    fn operational_addons(&self) -> Vec<InstalledAddon> {
        self.addons
            .list()
            .into_iter()
            .filter(|a| a.enabled && a.permissions.network && a.status != AddonStatus::Unreachable)
            .collect()
    }

    fn catalog_defs_within(addons: &[InstalledAddon]) -> Vec<CatalogDef> {
        let mut out = Vec::new();
        for addon in addons {
            if !addon.permissions.permits_resource("catalog")
                || !addon.manifest.has_resource("catalog")
            {
                continue;
            }
            for cat in &addon.manifest.catalogs {
                let mut genres: Vec<String> = Vec::new();
                let push = |genres: &mut Vec<String>, value: &str| {
                    let t = value.trim();
                    if !t.is_empty() && !genres.iter().any(|g| g == t) {
                        genres.push(t.to_string());
                    }
                };
                if let Some(cat_genres) = &cat.genres {
                    for g in cat_genres {
                        push(&mut genres, g);
                    }
                }
                for g in cat.extra_options("genre") {
                    push(&mut genres, &g);
                }
                out.push(CatalogDef {
                    addon_id: addon.id.clone(),
                    addon_name: addon.name.clone(),
                    media_type: cat.media_type.clone(),
                    id: cat.id.clone(),
                    name: cat.display_name(),
                    extra_supported: cat.supported_extras(),
                    genres,
                });
            }
        }
        out
    }

    /// All catalogs exposed by currently enabled, operational add-ons.
    pub fn catalogs(&self) -> Vec<CatalogDef> {
        Self::catalog_defs_within(&self.operational_addons())
    }

    pub fn catalogs_for(&self, media_type: &str) -> Vec<CatalogDef> {
        let mut defs = self.catalogs();
        defs.retain(|d| d.media_type == media_type);
        defs
    }

    fn resolve_catalog(&self, catalog: &CatalogRef) -> Result<ResolvedCatalog> {
        let media_type = catalog.media_type.trim();
        let id = catalog.id.trim();
        if media_type.is_empty() || id.is_empty() {
            return Err(LaflixError::InvalidInput(
                "catalog reference requires non-empty type and id".into(),
            ));
        }

        if let Some(addon_id) = catalog.addon_id.as_deref().map(str::trim).filter(|s| !s.is_empty())
        {
            let addon = self
                .addons
                .get(addon_id)
                .ok_or_else(|| LaflixError::NotFound(format!("add-on '{addon_id}' is not installed")))?;
            if !addon.enabled {
                return Err(LaflixError::PermissionDenied(format!(
                    "add-on '{addon_id}' is disabled"
                )));
            }
            if !addon.permissions.network || !addon.permissions.permits_resource("catalog") {
                return Err(LaflixError::PermissionDenied(format!(
                    "add-on '{addon_id}' is not permitted to use resource 'catalog'"
                )));
            }
            if addon.status == AddonStatus::Unreachable {
                return Err(LaflixError::Unavailable(format!(
                    "add-on '{addon_id}' is currently unreachable"
                )));
            }
            if !addon.manifest.has_resource("catalog") {
                return Err(LaflixError::NotFound(format!(
                    "add-on '{addon_id}' does not expose a catalog resource"
                )));
            }
            let found = addon
                .manifest
                .catalogs
                .iter()
                .find(|c| c.media_type == media_type && c.id == id)
                .cloned()
                .ok_or_else(|| {
                    LaflixError::NotFound(format!(
                        "add-on '{addon_id}' has no catalog '{media_type}/{id}'"
                    ))
                })?;
            return Ok(ResolvedCatalog {
                addon,
                catalog: found,
            });
        }

        for addon in self.operational_addons() {
            if !addon.permissions.permits_resource("catalog")
                || !addon.manifest.has_resource("catalog")
            {
                continue;
            }
            if let Some(found) = addon
                .manifest
                .catalogs
                .iter()
                .find(|c| c.media_type == media_type && c.id == id)
                .cloned()
            {
                return Ok(ResolvedCatalog {
                    addon,
                    catalog: found,
                });
            }
        }
        Err(LaflixError::NotFound(format!(
            "no enabled add-on exposes catalog '{media_type}/{id}'"
        )))
    }

    // -- caching -----------------------------------------------------------

    async fn cache_get_value(&self, key: &str) -> Option<Value> {
        if self.cache_ttl_secs == 0 {
            return None;
        }
        match self.cache.get(key).await {
            Ok(v) => v,
            Err(err) => {
                tracing::warn!(key = %key, error = %err, "metadata cache read failed; ignoring");
                None
            }
        }
    }

    async fn cache_put_value(&self, key: &str, value: &Value) {
        if self.cache_ttl_secs == 0 {
            return;
        }
        let ttl = i64::try_from(self.cache_ttl_secs).unwrap_or(i64::MAX);
        if let Err(err) = self.cache.put(key, value, ttl).await {
            tracing::warn!(key = %key, error = %err, "metadata cache write failed; ignoring");
        }
    }

    fn timeout_error(&self, what: &str) -> LaflixError {
        LaflixError::Timeout(format!(
            "{what} timed out after {} ms",
            self.addon_timeout.as_millis()
        ))
    }

    // -- catalog fetch -----------------------------------------------------

    /// Fetch one catalog page. `CatalogRef.addon_id = None` resolves to the
    /// first enabled add-on exposing `(media_type, id)`. Adds `skip` to the
    /// extra params when the catalog supports it (or the caller already sent
    /// one), caches the normalized page and returns it.
    pub async fn catalog(
        &self,
        catalog: &CatalogRef,
        extra: &[(String, String)],
        skip: u32,
    ) -> Result<CatalogPage> {
        let resolved = self.resolve_catalog(catalog)?;

        let mut effective: Vec<(String, String)> = extra
            .iter()
            .filter(|(k, _)| !k.trim().is_empty())
            .cloned()
            .collect();
        if skip > 0
            && (resolved.catalog.supports_extra("skip")
                || effective.iter().any(|(k, _)| k == "skip"))
        {
            effective.retain(|(k, _)| k != "skip");
            effective.push(("skip".to_string(), skip.to_string()));
        }

        let key = catalog_cache_key(
            &resolved.addon.id,
            &resolved.catalog.media_type,
            &resolved.catalog.id,
            &effective,
            skip,
        );
        if let Some(value) = self.cache_get_value(&key).await {
            match serde_json::from_value::<CatalogPage>(value) {
                Ok(mut page) => {
                    page.skip = skip;
                    return Ok(page);
                }
                Err(err) => {
                    tracing::warn!(key = %key, error = %err, "ignoring corrupt cached catalog page");
                }
            }
        }

        let what = format!(
            "catalog '{}/{}' from add-on '{}'",
            resolved.catalog.media_type, resolved.catalog.id, resolved.addon.id
        );
        let fut = self.addons.client().fetch_catalog(
            &resolved.addon,
            &resolved.catalog.id,
            &resolved.catalog.media_type,
            &effective,
        );
        let mut page = match tokio::time::timeout(self.addon_timeout, fut).await {
            Ok(inner) => inner?,
            Err(_) => return Err(self.timeout_error(&what)),
        };
        page.skip = skip;
        page.addon_id = resolved.addon.id.clone();
        page.catalog_id = resolved.catalog.id.clone();
        page.name = resolved.catalog.display_name();
        page.media_type = MediaType::parse(&resolved.catalog.media_type);

        if let Ok(value) = serde_json::to_value(&page) {
            self.cache_put_value(&key, &value).await;
        }
        Ok(page)
    }

    /// Browse a catalog with optional genre/year filters and pagination.
    /// `genre` is forwarded when the catalog supports it; year-shaped catalogs
    /// (id `year` or whose genre options are all years) receive the year as
    /// the `genre` extra. Remaining filters are applied locally.
    pub async fn discover(
        &self,
        catalog: &CatalogRef,
        filters: &DiscoverFilters,
        skip: u32,
    ) -> Result<CatalogPage> {
        let resolved = self.resolve_catalog(catalog)?;

        let mut extra: Vec<(String, String)> = Vec::new();
        let genre = filters
            .genres
            .iter()
            .map(|g| g.trim())
            .find(|g| !g.is_empty());
        if let Some(genre) = genre {
            if resolved.catalog.supports_extra("genre") {
                extra.push(("genre".to_string(), genre.to_string()));
            }
        } else if let Some(year) = filters
            .year
            .as_deref()
            .map(str::trim)
            .filter(|y| !y.is_empty())
        {
            let is_year_catalog =
                resolved.catalog.id == "year" || genre_options_are_years(&resolved.catalog);
            if is_year_catalog && resolved.catalog.supports_extra("genre") {
                extra.push(("genre".to_string(), year.to_string()));
            }
        }

        let mut page = self.catalog(catalog, &extra, skip).await?;
        page.items.retain(|item| matches_filters(item, filters));
        Ok(page)
    }

    // -- metadata ----------------------------------------------------------

    /// Fetch full detail, trying every eligible add-on concurrently and
    /// merging the first success with any fields it lacks from the others.
    pub async fn meta(&self, media_type: &str, id: &str) -> Result<MetaDetail> {
        let media_type = media_type.trim();
        let id = id.trim();
        if media_type.is_empty() || id.is_empty() {
            return Err(LaflixError::InvalidInput(
                "meta request requires non-empty media type and id".into(),
            ));
        }

        let key = format!("meta:{media_type}:{id}");
        if let Some(value) = self.cache_get_value(&key).await {
            match serde_json::from_value::<MetaDetail>(value) {
                Ok(detail) => return Ok(detail),
                Err(err) => {
                    tracing::warn!(key = %key, error = %err, "ignoring corrupt cached meta detail");
                }
            }
        }

        let candidates: Vec<(usize, InstalledAddon)> = self
            .operational_addons()
            .into_iter()
            .filter(|a| {
                a.permissions.permits_resource("meta")
                    && a.manifest.supports_resource("meta", media_type, id)
            })
            .enumerate()
            .collect();
        if candidates.is_empty() {
            return Err(LaflixError::NotFound(format!(
                "no add-on returned metadata for {media_type}/{id}"
            )));
        }

        let outcomes: Vec<(usize, InstalledAddon, Result<MetaDetail>)> = stream::iter(candidates)
            .map(|(index, addon)| async move {
                let fut = self.addons.client().fetch_meta(&addon, media_type, id);
                let result = match tokio::time::timeout(self.addon_timeout, fut).await {
                    Ok(inner) => inner,
                    Err(_) => Err(self.timeout_error(&format!(
                        "meta request for {media_type}/{id} on add-on '{}'",
                        addon.id
                    ))),
                };
                (index, addon, result)
            })
            .buffer_unordered(META_CONCURRENCY)
            .collect()
            .await;
        let mut outcomes = outcomes;
        outcomes.sort_by_key(|(index, _, _)| *index);

        let mut successes: Vec<(InstalledAddon, MetaDetail)> = Vec::new();
        let mut failures: Vec<String> = Vec::new();
        let mut all_not_found = true;
        for (_, addon, result) in outcomes {
            match result {
                Ok(detail) => successes.push((addon, detail)),
                Err(err) => {
                    if !is_missing_meta_error(&err) {
                        all_not_found = false;
                    }
                    failures.push(format!("{}: {err}", addon.name));
                }
            }
        }

        let mut successes = successes.into_iter();
        let Some((first_addon, mut detail)) = successes.next() else {
            // A metadata add-on answering 404/NotFound for an unknown id means
            // "no such title", not an internal error.
            if all_not_found && !failures.is_empty() {
                return Err(LaflixError::NotFound(format!(
                    "no add-on returned metadata for {media_type}/{id}"
                )));
            }
            return Err(LaflixError::Upstream(format!(
                "no add-on returned metadata for {media_type}/{id}: {}",
                failures.join("; ")
            )));
        };

        let mut sources = vec![first_addon.id.clone()];
        for (addon, fallback) in successes {
            if !sources.contains(&addon.id) {
                sources.push(addon.id.clone());
            }
            merge_detail_fallback(&mut detail, &fallback);
        }
        detail.media.addon_id = Some(first_addon.id.clone());
        detail.sources = sources;

        if let Ok(value) = serde_json::to_value(&detail) {
            self.cache_put_value(&key, &value).await;
        }
        Ok(detail)
    }

    // -- search ------------------------------------------------------------

    /// Search across every search-capable catalog of the requested types.
    /// `types` empty → `movie` + `series`; `anime` queries `series` catalogs
    /// with a `genre=Animation` extra when the catalog supports `genre`.
    pub async fn search(
        &self,
        query: &str,
        types: &[String],
        filters: &DiscoverFilters,
    ) -> Result<SearchResponse> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(SearchResponse {
                query: String::new(),
                results: Vec::new(),
                sections: Vec::new(),
                suggestions: Vec::new(),
                total: 0,
                warnings: Vec::new(),
            });
        }

        let mut requested: Vec<String> = Vec::new();
        for t in types {
            let t = t.trim().to_ascii_lowercase();
            if !t.is_empty() && !requested.contains(&t) {
                requested.push(t);
            }
        }
        if requested.is_empty() {
            requested.push("movie".to_string());
            requested.push("series".to_string());
        }

        let addons = self.operational_addons();
        let mut plan: Vec<SearchJob> = Vec::new();
        for addon in &addons {
            if !addon.permissions.permits_resource("catalog")
                || !addon.manifest.has_resource("catalog")
            {
                continue;
            }
            for requested_type in &requested {
                let (catalog_type, mut extra) = if requested_type == "anime" {
                    (
                        "series",
                        vec![("search".to_string(), q.to_string())],
                    )
                } else {
                    (
                        requested_type.as_str(),
                        vec![("search".to_string(), q.to_string())],
                    )
                };
                let Some(cat) = select_search_catalog(addon, catalog_type) else {
                    continue;
                };
                let mut genre_filter = None;
                if requested_type == "anime" && cat.supports_extra("genre") {
                    extra.push(("genre".to_string(), "Animation".to_string()));
                    genre_filter = Some("Animation".to_string());
                }
                plan.push(SearchJob {
                    index: plan.len(),
                    addon: addon.clone(),
                    catalog: cat.clone(),
                    extra,
                    genre_filter,
                });
            }
        }

        let outcomes: Vec<(
            usize,
            InstalledAddon,
            ManifestCatalog,
            Option<String>,
            Result<CatalogPage>,
        )> = stream::iter(plan)
            .map(|job| async move {
                let fut = self.addons.client().fetch_catalog(
                    &job.addon,
                    &job.catalog.id,
                    &job.catalog.media_type,
                    &job.extra,
                );
                let result = match tokio::time::timeout(self.addon_timeout, fut).await {
                    Ok(inner) => inner,
                    Err(_) => {
                        let addon_name = job.addon.name.clone();
                        let catalog_name = job.catalog.display_name();
                        Err(self.timeout_error(&format!(
                            "search on add-on '{addon_name}' catalog '{catalog_name}'"
                        )))
                    }
                };
                (
                    job.index,
                    job.addon,
                    job.catalog,
                    job.genre_filter,
                    result,
                )
            })
            .buffer_unordered(SEARCH_CONCURRENCY)
            .collect()
            .await;
        let mut outcomes = outcomes;
        outcomes.sort_by_key(|(index, _, _, _, _)| *index);

        let mut sections: Vec<CatalogSection> = Vec::new();
        let mut merged: Vec<MediaSummary> = Vec::new();
        let mut merged_index: std::collections::HashMap<(String, MediaType), usize> =
            std::collections::HashMap::new();
        let mut warnings: Vec<String> = Vec::new();

        for (_, addon, cat, genre_filter, result) in outcomes {
            match result {
                Ok(page) => {
                    let items: Vec<MediaSummary> = page
                        .items
                        .into_iter()
                        .filter(|item| matches_filters(item, filters))
                        .collect();
                    if items.is_empty() {
                        continue;
                    }
                    let display = cat.display_name();
                    let dto = CatalogRefDto {
                        addon_id: addon.id.clone(),
                        media_type: cat.media_type.clone(),
                        id: cat.id.clone(),
                        name: display.clone(),
                        genre: genre_filter,
                    };
                    let section = CatalogSection {
                        id: format!("{}:{}:{}", addon.id, cat.media_type, cat.id),
                        title: format!("{} · {}", display, addon.name),
                        layout: SectionLayout::Poster,
                        total: Some(items.len() as u32),
                        items: items.clone(),
                        catalog: Some(dto),
                    };
                    sections.push(section);
                    merge_summaries(&mut merged, &mut merged_index, items);
                }
                Err(err) => {
                    warnings.push(format!(
                        "add-on '{}' catalog '{}': {err}",
                        addon.name,
                        cat.display_name()
                    ));
                }
            }
        }

        let total = merged.len();
        Ok(SearchResponse {
            query: q.to_string(),
            results: merged,
            sections,
            suggestions: Vec::new(),
            total,
            warnings,
        })
    }
}

struct SearchJob {
    index: usize,
    addon: InstalledAddon,
    catalog: ManifestCatalog,
    extra: Vec<(String, String)>,
    genre_filter: Option<String>,
}

/// An add-on answering 404 / NotFound for a meta request simply does not know
/// the title; anything else is a real upstream failure.
fn is_missing_meta_error(err: &LaflixError) -> bool {
    match err {
        LaflixError::NotFound(_) => true,
        LaflixError::Upstream(message) => message.contains("HTTP 404"),
        _ => false,
    }
}

/// First catalog of `media_type` that supports the `search` extra, preferring
/// id `top` when several do.
fn select_search_catalog<'a>(
    addon: &'a InstalledAddon,
    media_type: &str,
) -> Option<&'a ManifestCatalog> {
    let mut first = None;
    for cat in &addon.manifest.catalogs {
        if cat.media_type == media_type && cat.supports_extra("search") {
            if cat.id == "top" {
                return Some(cat);
            }
            if first.is_none() {
                first = Some(cat);
            }
        }
    }
    first
}

fn genre_options_are_years(catalog: &ManifestCatalog) -> bool {
    let options = catalog.extra_options("genre");
    !options.is_empty()
        && options.iter().all(|o| {
            let t = o.trim();
            t.len() == 4 && t.chars().all(|c| c.is_ascii_digit())
        })
}

/// Cache key: `catalog:{addon_id}:{type}:{id}:{extra_json}:{skip}` where
/// `extra_json` is the sorted extra pairs serialized as JSON.
pub(crate) fn catalog_cache_key(
    addon_id: &str,
    media_type: &str,
    catalog_id: &str,
    extra: &[(String, String)],
    skip: u32,
) -> String {
    let mut sorted = extra.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let extra_json = serde_json::to_string(&sorted).unwrap_or_else(|_| "[]".to_string());
    format!("catalog:{addon_id}:{media_type}:{catalog_id}:{extra_json}:{skip}")
}

/// Local filter application shared by discover and search.
fn matches_filters(item: &MediaSummary, filters: &DiscoverFilters) -> bool {
    if let Some(min_rating) = filters.min_rating {
        match item.imdb_rating {
            Some(rating) if rating >= min_rating => {}
            _ => return false,
        }
    }

    if let Some(year) = filters
        .year
        .as_deref()
        .map(str::trim)
        .filter(|y| !y.is_empty())
    {
        let year_matches = item.year.as_deref().map(str::trim) == Some(year)
            || item
                .release_info
                .as_deref()
                .map(|ri| {
                    let ri = ri.trim();
                    ri == year || ri.starts_with(year)
                })
                .unwrap_or(false);
        if !year_matches {
            return false;
        }
    }

    let wanted_genres: Vec<String> = filters
        .genres
        .iter()
        .map(|g| g.trim().to_ascii_lowercase())
        .filter(|g| !g.is_empty())
        .collect();
    if !wanted_genres.is_empty() {
        let genre_matches = item.genres.iter().any(|g| {
            let gl = g.to_ascii_lowercase();
            wanted_genres
                .iter()
                .any(|want| gl == *want || gl.contains(want.as_str()))
        });
        if !genre_matches {
            return false;
        }
    }
    true
}

fn completeness(item: &MediaSummary) -> u32 {
    let mut score = 0;
    if item.poster.is_some() {
        score += 2;
    }
    if item.background.is_some() {
        score += 2;
    }
    if item.description.is_some() {
        score += 2;
    }
    if item.logo.is_some() {
        score += 1;
    }
    if item.year.is_some() {
        score += 1;
    }
    if item.imdb_rating.is_some() {
        score += 1;
    }
    if !item.genres.is_empty() {
        score += 1;
    }
    if item.runtime.is_some() {
        score += 1;
    }
    score
}

/// Merge search hits in first-seen order; duplicates (same id + type) keep
/// whichever record carries more complete metadata.
fn merge_summaries(
    merged: &mut Vec<MediaSummary>,
    index: &mut std::collections::HashMap<(String, MediaType), usize>,
    items: Vec<MediaSummary>,
) {
    for item in items {
        let key = (item.id.clone(), item.media_type);
        if let Some(&pos) = index.get(&key) {
            if completeness(&item) > completeness(&merged[pos]) {
                merged[pos] = item;
            }
        } else {
            index.insert(key, merged.len());
            merged.push(item);
        }
    }
}

fn fill_string(target: &mut Option<String>, source: &Option<String>) {
    if target.is_none() {
        *target = source.clone();
    }
}

/// Fill fields the primary metadata record lacks from a secondary add-on's
/// response. Identity fields (`id`, `type`, `name`, `addon_id`) never change.
fn merge_detail_fallback(primary: &mut MetaDetail, fallback: &MetaDetail) {
    let p = &mut primary.media;
    let f = &fallback.media;
    fill_string(&mut p.poster, &f.poster);
    fill_string(&mut p.background, &f.background);
    fill_string(&mut p.logo, &f.logo);
    fill_string(&mut p.year, &f.year);
    fill_string(&mut p.release_info, &f.release_info);
    fill_string(&mut p.description, &f.description);
    fill_string(&mut p.runtime, &f.runtime);
    if p.imdb_rating.is_none() {
        p.imdb_rating = f.imdb_rating;
    }
    for g in &f.genres {
        if !p.genres.contains(g) {
            p.genres.push(g.clone());
        }
    }

    for (target, source) in [
        (&mut primary.cast, &fallback.cast),
        (&mut primary.director, &fallback.director),
        (&mut primary.writer, &fallback.writer),
    ] {
        for item in source {
            if !target.contains(item) {
                target.push(item.clone());
            }
        }
    }
    fill_string(&mut primary.country, &fallback.country);
    fill_string(&mut primary.awards, &fallback.awards);
    fill_string(&mut primary.website, &fallback.website);

    if primary.videos.is_empty() && !fallback.videos.is_empty() {
        primary.videos = fallback.videos.clone();
    }
    if !fallback.similar.is_empty() {
        for sim in &fallback.similar {
            let exists = primary
                .similar
                .iter()
                .any(|s| s.id == sim.id && s.media_type == sim.media_type);
            if !exists && primary.similar.len() < 50 {
                primary.similar.push(sim.clone());
            }
        }
    }
    for yt in &fallback.trailer_youtube_ids {
        if !primary.trailer_youtube_ids.contains(yt) && primary.trailer_youtube_ids.len() < 50 {
            primary.trailer_youtube_ids.push(yt.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use laflix_core::CatalogExtra;

    #[test]
    fn cache_key_sorts_extra_pairs() {
        let a = vec![
            ("search".to_string(), "matrix".to_string()),
            ("genre".to_string(), "Action".to_string()),
        ];
        let b = vec![
            ("genre".to_string(), "Action".to_string()),
            ("search".to_string(), "matrix".to_string()),
        ];
        let ka = catalog_cache_key("org.x", "movie", "top", &a, 100);
        let kb = catalog_cache_key("org.x", "movie", "top", &b, 100);
        assert_eq!(ka, kb);
        assert_eq!(
            ka,
            r#"catalog:org.x:movie:top:[["genre","Action"],["search","matrix"]]:100"#
        );
    }

    #[test]
    fn filters_match_genre_year_and_rating() {
        let mut item = MediaSummary::new("tt1", MediaType::Movie, "The Matrix");
        item.release_info = Some("1999".into());
        item.year = Some("1999".into());
        item.imdb_rating = Some(8.7);
        item.genres = vec!["Action".into(), "Sci-Fi".into()];

        let no_filters = DiscoverFilters::default();
        assert!(matches_filters(&item, &no_filters));

        let mut f = DiscoverFilters {
            genres: vec!["sci-fi".into()],
            ..Default::default()
        };
        assert!(matches_filters(&item, &f));
        f.genres = vec!["comedy".into()];
        assert!(!matches_filters(&item, &f));

        let f = DiscoverFilters {
            year: Some("1999".into()),
            ..Default::default()
        };
        assert!(matches_filters(&item, &f));
        let f = DiscoverFilters {
            year: Some("2000".into()),
            ..Default::default()
        };
        assert!(!matches_filters(&item, &f));

        let f = DiscoverFilters {
            min_rating: Some(8.8),
            ..Default::default()
        };
        assert!(!matches_filters(&item, &f));
        let f = DiscoverFilters {
            min_rating: Some(8.5),
            ..Default::default()
        };
        assert!(matches_filters(&item, &f));

        // Missing rating never passes a min_rating filter.
        item.imdb_rating = None;
        assert!(!matches_filters(&item, &f));
    }

    #[test]
    fn completeness_prefers_poster_background_description() {
        let bare = MediaSummary::new("tt1", MediaType::Movie, "Bare");
        let mut rich = bare.clone();
        rich.poster = Some("p".into());
        rich.background = Some("b".into());
        rich.description = Some("d".into());
        assert!(completeness(&rich) > completeness(&bare));

        let mut merged = Vec::new();
        let mut index = std::collections::HashMap::new();
        merge_summaries(&mut merged, &mut index, vec![bare.clone(), rich.clone()]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].description.as_deref(), Some("d"));
        // A later, poorer duplicate must not overwrite the richer record.
        merge_summaries(&mut merged, &mut index, vec![bare]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].poster.as_deref(), Some("p"));
    }

    #[test]
    fn genre_options_look_like_year_catalogs() {
        let mk = |id: &str, options: Vec<&str>| ManifestCatalog {
            media_type: "movie".into(),
            id: id.into(),
            name: None,
            genres: None,
            extra: vec![CatalogExtra::Full {
                name: "genre".into(),
                options: Some(options.into_iter().map(String::from).collect()),
                is_required: None,
                options_limit: None,
            }],
            extra_supported: vec![],
            extra_required: vec![],
        };
        assert!(genre_options_are_years(&mk("year", vec!["2024", "2023", "1999"])));
        assert!(!genre_options_are_years(&mk("top", vec!["Action", "Drama"])));
        assert!(!genre_options_are_years(&mk("top", vec![])));
    }
}
