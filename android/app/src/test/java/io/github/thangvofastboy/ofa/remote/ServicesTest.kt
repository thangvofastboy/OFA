package io.github.thangvofastboy.ofa.remote

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ServicesTest {
    @Test
    fun buildsAndValidatesK8sArgoAndSkillArgs() {
        assertEquals(
            listOf("k8s", "pods", "--context", "prod", "--namespace", "app"),
            k8sPodsArgs("prod", "app"),
        )
        assertNull(k8sPodsArgs("--evil", "app"))
        assertNull(k8sPodsArgs("prod", "BAD"))

        assertEquals(
            listOf("k8s", "scale", "--context", "prod", "--namespace", "app", "--deployment", "web", "--replicas", "3"),
            k8sScaleArgs("prod", "app", "web", 3),
        )
        assertNull(k8sScaleArgs("prod", "app", "web", 101))
        assertEquals(
            listOf("k8s", "restart", "--context", "prod", "--namespace", "app", "--deployment", "web"),
            k8sRestartArgs("prod", "app", "web"),
        )

        assertEquals(listOf("argocd", "sync", "web-prod"), argoSyncArgs("web-prod"))
        assertNull(argoSyncArgs("--all"))
        assertEquals(listOf("argocd", "rollback", "web-prod", "--revision", "7"), argoRollbackArgs("web-prod", 7))
        assertNull(argoRollbackArgs("web-prod", 0))

        assertEquals(listOf("skills", "enable", "rust"), skillToggleArgs("rust", true))
        assertNull(skillToggleArgs("-bad", false))
    }

    @Test
    fun parsesK8sArgoGrafanaAndSkillsJson() {
        val (current, ctxs) = parseK8sContexts(JSONObject("""{"current":"prod","contexts":["prod","dev"]}"""))
        assertEquals("prod", current)
        assertEquals(listOf("prod", "dev"), ctxs)

        val pods = parseK8sPods(JSONObject("""{"pods":[{"name":"web-1","status":"Running","ready":1,"containers":1,"restarts":0}]}"""))
        assertEquals(1, pods.size)
        assertEquals("Running", pods[0].status)

        val apps = parseArgoApps(JSONObject("""{"apps":[{"name":"web","project":"default","namespace":"app","revision":"main","sync":"Synced","health":"Healthy"}]}"""))
        assertEquals(1, apps.size)
        assertEquals("Synced", apps[0].sync)

        val alerts = parseGrafanaAlerts(JSONObject("""{"alerts":[{"name":"HighCPU","summary":"95%","state":"active"}]}"""))
        assertEquals(1, alerts.size)
        assertEquals("HighCPU", alerts[0].name)

        val dashes = parseGrafanaDashboards(JSONObject("""{"dashboards":[{"title":"API","url":"/d/api"}]}"""))
        assertEquals(1, dashes.size)
        assertEquals("/d/api", dashes[0].url)

        val skills = parseSkills(JSONArray("""[{"category":"dev","name":"rust","on":true}]"""))
        assertEquals(1, skills.size)
        assertTrue(skills[0].on)
    }
}
